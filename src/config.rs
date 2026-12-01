use crate::logging::Level;
use serde::Deserialize;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG: &str = "dm-upgrade-remind.toml";

#[derive(Default, Deserialize, clap::Args)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// 低版本或源实例的完整版本号
    #[arg(long)]
    pub low_version: Option<String>,
    /// 目标高版本的完整版本号
    #[arg(long)]
    pub high_version: Option<String>,
    /// 源实例的 V$DM_INI 导出 CSV
    #[arg(long)]
    pub instance: Option<PathBuf>,
    /// Markdown 评审报告路径
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// 日志文件路径
    #[arg(long)]
    pub log_file: Option<PathBuf>,
    /// 最低日志级别
    #[arg(long, value_enum)]
    pub log_level: Option<Level>,
}

fn read_settings(path: &Path, explicit: bool) -> Result<Settings, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if !explicit && err.kind() == ErrorKind::NotFound => {
            return Ok(Settings::default());
        }
        Err(err) => return Err(format!("读取配置 {} 失败：{err}", path.display())),
    };
    toml::from_str(&text).map_err(|err: toml::de::Error| {
        let line = err
            .span()
            .map(|span| {
                let n = text.as_bytes()[..span.start]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count()
                    + 1;
                format!("（第 {n} 行）")
            })
            .unwrap_or_default();
        format!(
            "配置 {}{line} 无效，请检查 TOML 语法、字段名和字段类型",
            path.display()
        )
    })
}

fn version(cli: Option<String>, file: Option<String>, key: &str) -> Result<Option<String>, String> {
    cli.or(file)
        .map(|raw| {
            let value = raw.trim();
            if value.is_empty() {
                Err(format!("{key} 须为非空版本号"))
            } else {
                Ok(value.to_owned())
            }
        })
        .transpose()
}

fn resolve_path(
    cli: Option<PathBuf>,
    file: Option<PathBuf>,
    base: &Path,
    key: &str,
) -> Result<Option<PathBuf>, String> {
    let from_cli = cli.is_some();
    cli.or(file)
        .map(|path| {
            if path.to_str().is_some_and(|s| s.trim().is_empty()) {
                Err(format!("{key} 须为非空路径"))
            } else if from_cli {
                Ok(path)
            } else {
                Ok(base.join(path))
            }
        })
        .transpose()
}

pub fn resolve(cli: Settings, config: Option<&Path>) -> Result<Settings, String> {
    let path = config.unwrap_or_else(|| Path::new(DEFAULT_CONFIG));
    let file = read_settings(path, config.is_some())?;
    let base = path.parent().unwrap_or(Path::new(""));
    Ok(Settings {
        low_version: version(cli.low_version, file.low_version, "low_version")?,
        high_version: version(cli.high_version, file.high_version, "high_version")?,
        instance: resolve_path(cli.instance, file.instance, base, "instance")?,
        output: resolve_path(cli.output, file.output, base, "output")?,
        log_file: resolve_path(cli.log_file, file.log_file, base, "log_file")?,
        log_level: cli.log_level.or(file.log_level),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn config_relative_paths_follow_config_but_cli_paths_follow_working_directory() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("review.toml");
        let absolute = dir.path().join("logs/review.log");
        fs::write(&file, format!(
            "low_version=' OLD '\nhigh_version='unused'\ninstance='data/export.csv'\noutput='config.md'\nlog_file='{}'\n",
            absolute.display()
        )).unwrap();
        let cli = Settings {
            high_version: Some(" NEW ".into()),
            output: Some("cli.md".into()),
            ..Settings::default()
        };
        let merged = resolve(cli, Some(&file)).unwrap();
        assert_eq!(merged.low_version.as_deref(), Some("OLD"));
        assert_eq!(merged.high_version.as_deref(), Some("NEW"));
        assert_eq!(merged.instance, Some(dir.path().join("data/export.csv")));
        assert_eq!(merged.output, Some(PathBuf::from("cli.md")));
        assert_eq!(merged.log_file, Some(absolute));
    }

    #[test]
    fn only_implicit_missing_file_is_ignored() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join(DEFAULT_CONFIG);
        assert!(
            read_settings(&missing, false)
                .unwrap()
                .high_version
                .is_none()
        );
        assert!(
            resolve(Settings::default(), Some(&missing))
                .err()
                .unwrap()
                .contains(DEFAULT_CONFIG)
        );
        assert!(read_settings(dir.path(), false).is_err());
    }

    #[test]
    fn reports_syntax_unknown_field_and_invalid_type_without_echoing_content() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("review.toml");
        for invalid in [
            "unknown='private-marker'",
            "output=['private-marker']",
            "log_level='private-marker'",
            "high_version='private-marker",
        ] {
            fs::write(&file, format!("# comment\n{invalid}")).unwrap();
            let err = resolve(Settings::default(), Some(&file)).err().unwrap();
            assert!(err.contains("review.toml"));
            assert!(err.contains("第 2 行"), "{err}");
            assert!(!err.contains("private-marker"));
        }
    }

    #[test]
    fn validates_effective_values_after_cli_overrides() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("review.toml");
        for key in [
            "low_version",
            "high_version",
            "instance",
            "output",
            "log_file",
        ] {
            fs::write(&file, format!("{key}='  '\n")).unwrap();
            let err = resolve(Settings::default(), Some(&file)).err().unwrap();
            assert!(err.contains(key));
            assert!(err.contains("非空"));
        }
        let cli = Settings {
            log_file: Some("cli.log".into()),
            ..Settings::default()
        };
        assert_eq!(
            resolve(cli, Some(&file)).unwrap().log_file,
            Some("cli.log".into())
        );
    }

    #[test]
    fn log_level_from_cli_takes_precedence_over_file() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("review.toml");
        fs::write(&file, "log_level='info'").unwrap();
        let from_file = resolve(Settings::default(), Some(&file)).unwrap();
        assert_eq!(from_file.log_level, Some(Level::Info));
        let cli = Settings {
            log_level: Some(Level::Debug),
            ..Settings::default()
        };
        assert_eq!(
            resolve(cli, Some(&file)).unwrap().log_level,
            Some(Level::Debug)
        );
    }

    #[test]
    fn example_versions_reference_bundled_builds() {
        let sample: Settings = toml::from_str(include_str!("../config.example.toml")).unwrap();
        let low = sample.low_version.unwrap();
        let high = sample.high_version.unwrap();
        assert_ne!(low, high);
        assert!(crate::catalog::find(&low).is_ok());
        assert!(crate::catalog::find(&high).is_ok());
    }
}
