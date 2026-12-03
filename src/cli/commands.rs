use super::{Shell, source};
use crate::{
    Failure, catalog, checklist, config, defaults, diagnostic, input, manager, output, releases,
    report,
};
use std::path::Path;

pub(super) fn completion_script(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash => include_str!("../../completions/dm-database-upgrade-remind.bash"),
        Shell::Zsh => include_str!("../../completions/_dm-database-upgrade-remind"),
    }
}

pub(super) fn plugin_metadata() -> String {
    let metadata = toml::toml! {
        api_version = 1
        id = (manager::PLUGIN_ID)
        name = (env!("CARGO_PKG_NAME"))
        description = (env!("CARGO_PKG_DESCRIPTION"))
        version = (env!("CARGO_PKG_VERSION"))
        [completions]
        bash = (completion_script(Shell::Bash))
        zsh = (completion_script(Shell::Zsh))
    };
    metadata.to_string()
}

pub(super) fn list_builtin() -> Result<(), Failure> {
    let mut list = String::new();
    for entry in catalog::CATALOGS {
        list.push_str(entry.number);
        list.push('\n');
    }
    output::stdout(&list)
}

pub(super) fn list(details: bool) -> Result<(), Failure> {
    let list = releases::list(&manager::plugin_data_dir()?, details)?;
    output::stdout(&list)
}

pub(super) fn add(build: &str) -> Result<(), Failure> {
    let key = releases::parse(build).map_err(Failure::Usage)?;
    let message = releases::record(&manager::plugin_data_dir()?, key, build.trim())?;
    output::stdout(&message)
}

pub(super) fn import(
    build: Option<&str>,
    path: &Path,
    counts: Option<defaults::Counts>,
) -> Result<(), Failure> {
    let build = build
        .map(releases::parse)
        .transpose()
        .map_err(Failure::Usage)?;
    let reader = source::open(path)?;
    let message = match build {
        Some(build) => defaults::import(&build, reader, counts)?,
        None => defaults::import_bundle(reader)?,
    };
    output::stdout(&message)
}

pub(super) fn verify(checklist: &Path, from: &Path, output: Option<&Path>) -> Result<(), Failure> {
    let destination = output::file_path(output);
    output::check_paths(Some(checklist), Some(from), destination, None, None)?;
    let plan_text = std::fs::read_to_string(checklist).map_err(|err| {
        format!(
            "读取清单 {} 失败：{}",
            checklist.display(),
            diagnostic::io_error(&err)
        )
    })?;
    let plan: checklist::Checklist =
        toml::from_str(&plan_text).map_err(|err| format!("验收清单格式错误：{err}"))?;
    let (build, data) = source::read(from, input::instance_bundle)?;
    let (report, complete) = plan.verify(&build, &data)?;
    output::write_report(destination, &report)?;
    if complete {
        Ok(())
    } else {
        Err(Failure::Findings)
    }
}

pub(super) fn diff(
    before: &Path,
    after: &Path,
    output: Option<&Path>,
    exit_code: bool,
) -> Result<(), Failure> {
    if config::is_stream(before) && config::is_stream(after) {
        return Err(Failure::Usage(
            "--before 和 --after 只能有一侧使用标准输入 (-)，请为另一侧指定实例包文件".into(),
        ));
    }
    let destination = output::file_path(output);
    for path in [before, after] {
        output::check_paths(None, Some(path), destination, None, None)?;
    }
    let (before_build, before_instance) = source::read(before, input::instance_bundle)?;
    let (after_build, after_instance) = source::read(after, input::instance_bundle)?;
    let (report, changed) = report::snapshots::render(
        report::InstanceExport {
            label: "前次",
            version: &before_build,
            source: &source::label(before),
            data: &before_instance,
        },
        report::InstanceExport {
            label: "后次",
            version: &after_build,
            source: &source::label(after),
            data: &after_instance,
        },
    );
    output::write_report(destination, &report)?;
    if exit_code && changed {
        return Err(Failure::Findings);
    }
    Ok(())
}
