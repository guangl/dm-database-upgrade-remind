use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default, clap::ValueEnum, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Error,
    Info,
    Debug,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
        }
    }
}

pub struct Logger {
    level: Level,
    file: Option<File>,
}

impl Logger {
    pub fn open(level: Option<Level>, path: Option<&Path>) -> Result<Self, String> {
        let file = path
            .map(|path| {
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|err| {
                        format!(
                            "无法打开日志文件 {}：{}",
                            path.display(),
                            crate::diagnostic::io_error(&err)
                        )
                    })
            })
            .transpose()?;
        let default_level = if file.is_some() {
            Level::Info
        } else {
            Level::Error
        };
        Ok(Self {
            level: level.unwrap_or(default_level),
            file,
        })
    }

    pub fn error(&mut self, message: &str) -> Result<(), String> {
        self.log(Level::Error, message)
    }

    pub fn info(&mut self, message: &str) -> Result<(), String> {
        self.log(Level::Info, message)
    }

    pub fn debug(&mut self, message: &str) -> Result<(), String> {
        self.log(Level::Debug, message)
    }

    fn log(&mut self, level: Level, message: &str) -> Result<(), String> {
        if level > self.level {
            return Ok(());
        }
        let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let mut line = format!("{timestamp} {} ", level.label());
        for ch in message.chars() {
            match ch {
                '\\' => line.push_str("\\\\"),
                '\r' => line.push_str("\\r"),
                '\n' => line.push_str("\\n"),
                '\t' => line.push_str("\\t"),
                // Also neutralize terminal controls and Unicode line separators.
                c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                    line.extend(c.escape_unicode());
                }
                c => line.push(c),
            }
        }
        line.push('\n');
        match &mut self.file {
            Some(file) => file.write_all(line.as_bytes()),
            None => io::stderr().lock().write_all(line.as_bytes()),
        }
        .map_err(|err| format!("写入日志失败：{}", crate::diagnostic::io_error(&err)))
    }
}

/// Create an independent incident log so even invalid or conflicting output
/// paths can be diagnosed without appending to an input or an existing report.
pub fn save_failure(message: &str) -> Result<PathBuf, String> {
    let dir = crate::manager::xdg_root("XDG_STATE_HOME", ".local/state")
        .unwrap_or_else(std::env::temp_dir)
        .join("dm-database-upgrade-remind/logs");
    let fail = |e: io::Error| format!("{}：{}", dir.display(), crate::diagnostic::io_error(&e));
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let file = tempfile::Builder::new()
        .prefix("error-")
        .suffix(".log")
        .tempfile_in(&dir)
        .map_err(fail)?;
    let (file, path) = file.into_parts();
    Logger {
        level: Level::Error,
        file: Some(file),
    }
    .error(message)?;
    path.keep().map_err(|e| fail(e.error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;

    #[test]
    fn appends_utc_records_and_filters_debug_by_default() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("review.log");
        std::fs::write(&path, "previous record\n").unwrap();
        let mut logger = Logger::open(None, Some(&path)).unwrap();
        logger.debug("hidden").unwrap();
        logger.info("生成报告").unwrap();
        logger
            .error("SQL\nINFO forged\r\t\\path\u{1b}\u{2028}\u{2029}")
            .unwrap();
        let content = std::fs::read_to_string(path).unwrap();
        let lines: Vec<_> = content.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "previous record");
        for line in &lines[1..] {
            let (timestamp, _) = line.split_once(' ').unwrap();
            assert!(timestamp.ends_with('Z'));
            assert!(DateTime::parse_from_rfc3339(timestamp).is_ok());
        }
        assert!(lines[1].ends_with(" INFO 生成报告"));
        assert!(lines[2].ends_with(r" ERROR SQL\nINFO forged\r\t\\path\u{1b}\u{2028}\u{2029}"));
    }

    #[test]
    fn explicit_level_overrides_output_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("review.log");
        let mut logger = Logger::open(Some(Level::Debug), Some(&path)).unwrap();
        logger.debug("visible").unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(" DEBUG visible")
        );
        let mut stderr = Logger::open(None, None).unwrap();
        assert_eq!(stderr.level, Level::Error);
        stderr.info("hidden").unwrap();
        assert!(stderr.file.is_none());
    }

    #[test]
    fn reports_open_and_write_errors() {
        let directory = tempfile::tempdir().unwrap();
        assert!(
            Logger::open(None, Some(directory.path()))
                .err()
                .unwrap()
                .contains("无法打开日志文件")
        );
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut logger = Logger {
            level: Level::Error,
            file: Some(File::open(file.path()).unwrap()),
        };
        assert!(logger.error("failed").unwrap_err().contains("写入日志失败"));
    }
}
