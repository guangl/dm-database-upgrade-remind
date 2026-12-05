use super::{ReviewOptions, source};
use crate::{Failure, config, defaults, input, logging, manager, output, releases, report};
use std::borrow::Cow;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(super) fn run(
    review_options: ReviewOptions,
    error_log: &mut Option<logging::Logger>,
) -> Result<(), Failure> {
    let config_path = manager::review_config(review_options.config)?;
    let mut settings = config::resolve(review_options.settings, config_path.as_deref())?;
    if settings.from.is_none() && settings.instance.is_none() && source::stdin_is_pipe() {
        settings.instance = Some(PathBuf::from("-"));
    }
    let output_path = output::file_path(settings.output.as_deref());
    output::check_paths(
        config_path
            .as_deref()
            .or(Some(Path::new(config::DEFAULT_CONFIG))),
        settings.from.as_deref().or(settings.instance.as_deref()),
        output_path,
        settings.log_file.as_deref(),
        settings.checklist.as_deref(),
    )?;
    if let Some(path) = settings.checklist.as_deref() {
        if config::is_stream(path) {
            return Err(Failure::Usage("--checklist 需要文件路径".into()));
        }
        if path.exists() {
            return Err(format!("验收清单已存在：{}", path.display()).into());
        }
    }
    let mut logger = logging::Logger::open(settings.log_level, settings.log_file.as_deref())?;
    if settings.log_file.is_some() {
        review(&settings, error_log.insert(logger))
    } else {
        review(&settings, &mut logger)
    }
}

struct SourceInstance<'a> {
    label: &'static str,
    source: Cow<'a, str>,
    data: input::Instance,
}

fn load_source(
    settings: &config::Settings,
) -> Result<(String, Option<SourceInstance<'_>>), Failure> {
    if let Some(path) = &settings.from {
        let (build, data) = source::read(path, input::instance_bundle)?;
        return Ok((
            build,
            Some(SourceInstance {
                label: "源实例采集包",
                source: source::label(path),
                data,
            }),
        ));
    }
    let low = settings.low_version.as_ref().ok_or_else(|| {
        Failure::Usage("缺少 --low-version、配置项 low_version 或 --from 实例采集包".into())
    })?;
    let instance = settings
        .instance
        .as_deref()
        .map(|path| {
            source::read(path, input::instance).map(|data| SourceInstance {
                label: "源实例 CSV",
                source: source::label(path),
                data,
            })
        })
        .transpose()?;
    Ok((low.clone(), instance))
}

fn review(settings: &config::Settings, logger: &mut logging::Logger) -> Result<(), Failure> {
    let started = Instant::now();
    let high = settings.high_version.as_deref().ok_or_else(|| {
        Failure::Usage(
            "请指定源版本 --low-version 或实例包 --from，以及目标版本 --to 或 --high-version"
                .into(),
        )
    })?;
    let (low, instance) = load_source(settings)?;
    logger.info(&format!("开始升级评审 {low} → {high}"))?;
    let path = output::file_path(settings.output.as_deref());
    let format = if settings.output.is_none() && io::stdout().is_terminal() {
        report::Format::Summary
    } else if path
        .and_then(Path::extension)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
    {
        report::Format::Html
    } else {
        report::Format::Markdown
    };
    let result = compare(&low, high, instance.as_ref(), format, logger)?;
    let destination = write_review(settings.output.as_deref(), &result)?;
    if let Some(plan_path) = &settings.checklist {
        output::create_checklist(plan_path, &result.checklist.template()?)?;
    }
    logger.info(&format!(
        "报告已写入{destination}，耗时 {} ms",
        started.elapsed().as_millis()
    ))?;
    Ok(())
}

fn write_review(output: Option<&Path>, result: &report::RenderedReview) -> Result<String, Failure> {
    let summary = &result.summary;
    let Some(report) = &result.report else {
        output::stdout(&format!("{summary}\n完整报告可用 -o review.html 保存。\n"))?;
        return Ok("终端摘要".into());
    };
    let path = output::file_path(output);
    output::write_report(path, report)?;
    if let Some(path) = path
        && io::stderr().is_terminal()
    {
        let _ = writeln!(
            io::stderr().lock(),
            "{summary}\n报告已保存到 {}",
            path.display()
        );
    }
    Ok(path.map_or_else(|| "标准输出".into(), |p| p.display().to_string()))
}

fn compare(
    low_number: &str,
    high_number: &str,
    instance: Option<&SourceInstance<'_>>,
    format: report::Format,
    logger: &mut logging::Logger,
) -> Result<report::RenderedReview, Failure> {
    let (low_build, high_build) = releases::resolve_pair(low_number, high_number)?;
    let low_number = low_build.number();
    let high_number = high_build.number();
    if low_build == high_build {
        return Err(Failure::Runtime("低版本和高版本的版本号相同".into()));
    }
    let missing = |n: &str| {
        format!(
            "未收录版本 {n}。可运行发行包中的 scripts/collect_defaults.py 采集，再用 dm-database-upgrade-remind import --bundle defaults.dmbundle 导入；已有 CSV 可用 dm-database-upgrade-remind import '{n}' defaults.csv"
        )
    };
    let snapshots = defaults::SnapshotIndex::scan(manager::plugin_data_dir())?;
    let high = snapshots
        .find(&high_build)?
        .ok_or_else(|| missing(&high_number))?;
    let low = snapshots.find(&low_build)?;
    if low.is_none() && instance.is_none() {
        return Err(missing(&low_number).into());
    }
    let high_entries = high.entries();
    let low_catalog = low
        .as_ref()
        .map(|snapshot| (snapshot.entries(), snapshot.source(), snapshot.verified()));
    logger.debug(&format!(
        "已载入默认清单：低版本 {}，高版本 {} 项；实例 CSV {} 条记录",
        low_catalog.as_ref().map_or_else(
            || "未收录".into(),
            |(entries, _, _)| format!("{} 项", entries.len()),
        ),
        high_entries.len(),
        instance.map_or(0, |export| export.data.rows.len())
    ))?;
    Ok(report::render(
        low_catalog
            .as_ref()
            .map(|(defaults, source, verified)| report::Version {
                number: &low_number,
                verified: *verified,
                source,
                defaults,
            }),
        report::Version {
            number: &high_number,
            verified: high.verified(),
            source: &high.source(),
            defaults: &high_entries,
        },
        instance.map(|export| report::InstanceExport {
            version: &low_number,
            label: export.label,
            source: &export.source,
            data: &export.data,
        }),
        format,
    ))
}
