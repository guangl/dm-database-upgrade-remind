use crate::logging;
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Debug)]
pub(crate) enum Failure {
    Usage(String),
    Runtime(String),
    /// The report was written and contains findings requested as an exit status.
    Findings,
    BrokenPipe,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Runtime(message)
    }
}

impl Failure {
    pub(crate) fn stdout(err: io::Error) -> Self {
        if cfg!(unix) && err.kind() == io::ErrorKind::BrokenPipe {
            Self::BrokenPipe
        } else {
            Self::Runtime(format!("输出失败：{}", crate::diagnostic::io_error(&err)))
        }
    }

    pub(crate) fn exit(self, logger: Option<&mut logging::Logger>) -> ExitCode {
        let (code, mut message) = match self {
            Self::Usage(message) => (2, message),
            Self::Runtime(message) => (1, message),
            Self::Findings => return ExitCode::from(3),
            Self::BrokenPipe => return ExitCode::from(141),
        };
        let mut stderr = io::stderr().lock();
        let _ = writeln!(stderr, "{message}");
        if let Some(logger) = logger {
            match logger.error(&message) {
                Ok(()) => return ExitCode::from(code),
                Err(reason) if reason != message => {
                    let _ = writeln!(stderr, "{reason}");
                    message.push('\n');
                    message.push_str(&reason);
                }
                Err(_) => {}
            }
        } else if code == 2 {
            return ExitCode::from(code);
        }
        match logging::save_failure(&message) {
            Ok(path) => {
                let _ = writeln!(stderr, "错误日志：{}", path.display());
            }
            Err(reason) => {
                let _ = writeln!(stderr, "无法保存错误日志：{reason}");
            }
        }
        ExitCode::from(code)
    }
}
