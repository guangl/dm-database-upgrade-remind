mod catalog;
mod config;
mod input;
mod logging;
mod output;
mod report;

use clap::Parser;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

#[derive(Parser)]
#[command(
    version,
    about = "离线比对达梦版本默认值，可导入实例 CSV，输出 Markdown 升级评审报告"
)]
struct Args {
    /// 输出 dm-cli 插件管理器需要的 TOML 元数据
    #[arg(long, exclusive = true)]
    dameng_plugin_info: bool,
    /// 列出内置清单的完整版本号，每行一个
    #[arg(long, exclusive = true)]
    list_versions: bool,
    /// 读取指定的 TOML 配置，默认查找当前目录的 dm-upgrade-remind.toml
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(flatten)]
    settings: config::Settings,
}

fn read_instance(path: &Path) -> Result<input::Instance, String> {
    let file = File::open(path).map_err(|err| format!("无法打开 {}：{err}", path.display()))?;
    input::instance(file).map_err(|err| format!("读取 {} 失败：{err}", path.display()))
}

fn load(entry: &catalog::Catalog) -> Result<input::Defaults, String> {
    input::defaults(entry.csv.as_bytes())
        .map_err(|err| format!("读取内置清单 {} 失败：{err}", entry.number))
}

fn compare(
    low_number: &str,
    high_number: &str,
    instance_path: Option<&Path>,
    logger: &mut logging::Logger,
) -> Result<String, String> {
    if low_number == high_number {
        return Err("低版本和高版本的版本号相同".into());
    }
    let high = catalog::find(high_number)?;
    let low = match catalog::find(low_number) {
        Ok(entry) => Some((entry, load(entry)?)),
        Err(_) if instance_path.is_some() => None,
        Err(err) => return Err(err),
    };
    let high_defaults = load(high)?;
    let instance = instance_path
        .map(|path| read_instance(path).map(|data| (path.to_string_lossy(), data)))
        .transpose()?;
    logger.debug(&format!(
        "已载入默认清单：低版本 {}，高版本 {} 项；实例 CSV {} 条记录",
        low.as_ref().map_or_else(
            || "未收录".into(),
            |(_, values)| format!("{} 项", values.len())
        ),
        high_defaults.len(),
        instance.as_ref().map_or(0, |(_, data)| data.rows.len())
    ))?;
    Ok(report::render(
        low.as_ref().map(|(entry, defaults)| report::Version {
            number: entry.number,
            source: entry.source,
            defaults,
        }),
        report::Version {
            number: high.number,
            source: high.source,
            defaults: &high_defaults,
        },
        instance
            .as_ref()
            .map(|(source, data)| report::InstanceExport {
                version: low_number,
                source,
                data,
            }),
    ))
}

fn review(settings: &config::Settings, logger: &mut logging::Logger) -> Result<(), String> {
    let low = settings
        .low_version
        .as_deref()
        .ok_or("缺少 --low-version 或配置项 low_version")?;
    let high = settings
        .high_version
        .as_deref()
        .ok_or("缺少 --high-version 或配置项 high_version")?;
    let started = Instant::now();
    logger.info(&format!("开始升级评审 {low} → {high}"))?;
    let report = compare(low, high, settings.instance.as_deref(), logger)?;
    output::write_report(settings.output.as_deref(), &report)?;
    let destination = settings
        .output
        .as_deref()
        .map_or_else(|| "标准输出".into(), |path| path.display().to_string());
    logger.info(&format!(
        "报告已写入{destination}，耗时 {} ms",
        started.elapsed().as_millis()
    ))
}

fn run(args: Args) -> Result<(), String> {
    if args.dameng_plugin_info {
        let metadata = toml::toml! {
            api_version = 1
            id = "dm_upgrade_remind"
            name = "达梦数据库升级参数评审"
            description = (env!("CARGO_PKG_DESCRIPTION"))
            version = (env!("CARGO_PKG_VERSION"))
        };
        return output::write_report(None, &metadata.to_string());
    }
    if args.list_versions {
        let mut list = String::new();
        for entry in catalog::CATALOGS {
            list.push_str(entry.number);
            list.push('\n');
        }
        return output::write_report(None, &list);
    }

    let settings = config::resolve(args.settings, args.config.as_deref())?;
    let config_path = args
        .config
        .as_deref()
        .unwrap_or_else(|| Path::new(config::DEFAULT_CONFIG));
    output::check_paths(
        Some(config_path),
        settings.instance.as_deref(),
        settings.output.as_deref(),
        settings.log_file.as_deref(),
    )?;
    let mut logger = logging::Logger::open(settings.log_level, settings.log_file.as_deref())?;
    let result = review(&settings, &mut logger);
    if let Err(error) = &result
        && settings.log_file.is_some()
    {
        logger
            .error(error)
            .map_err(|log_error| format!("{error}（{log_error}）"))?;
    }
    result
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_invalid_bundled_data_by_version() {
        let entry = catalog::Catalog {
            number: "test-build",
            source: "test-source",
            csv: "broken\n",
        };
        assert!(load(&entry).unwrap_err().contains("test-build"));
    }
}
