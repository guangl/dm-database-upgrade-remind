mod catalog;
mod config;
mod input;
mod logging;
mod manager;
mod output;
mod releases;
mod report;

use clap::Parser;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

#[derive(Clone, Copy, clap::ValueEnum)]
enum Shell {
    Bash,
    Zsh,
}

#[derive(Debug)]
enum Failure {
    Usage(String),
    Runtime(String),
    BrokenPipe,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Runtime(message)
    }
}

impl Failure {
    fn stdout(err: io::Error) -> Self {
        if cfg!(unix) && err.kind() == io::ErrorKind::BrokenPipe {
            Self::BrokenPipe
        } else {
            Self::Runtime(format!("输出失败：{err}"))
        }
    }

    fn exit(self) -> ExitCode {
        let (code, message) = match self {
            Self::Usage(message) => (2, message),
            Self::Runtime(message) => (1, message),
            Self::BrokenPipe => return ExitCode::from(141),
        };
        let _ = writeln!(io::stderr().lock(), "{message}");
        ExitCode::from(code)
    }
}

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
    /// 手动登记达梦完整构建号，与同版别的已知构建比较并去重
    #[arg(long, exclusive = true, value_name = "BUILD")]
    record_version: Option<String>,
    /// 列出内置和手动登记的已知构建
    #[arg(long, exclusive = true)]
    list_known_versions: bool,
    /// 将内置 DuckDB 参数库安装到 dm-cli 数据目录，并显示安装路径
    #[arg(long, exclusive = true)]
    install_data: bool,
    /// 输出 Bash 或 Zsh 补全脚本
    #[arg(long, value_enum, exclusive = true)]
    completions: Option<Shell>,
    /// 指定 TOML 配置，默认依次查找当前目录、dm-cli 配置目录
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(flatten)]
    settings: config::Settings,
}

fn read_instance(path: &Path) -> Result<input::Instance, String> {
    if config::is_stream(path) {
        return input::instance(io::stdin().lock())
            .map_err(|err| format!("读取标准输入失败：{err}"));
    }
    let file = File::open(path).map_err(|err| format!("无法打开 {}：{err}", path.display()))?;
    input::instance(file).map_err(|err| format!("读取 {} 失败：{err}", path.display()))
}

#[cfg(unix)]
fn stdin_is_pipe() -> bool {
    use std::os::unix::fs::FileTypeExt;
    same_file::Handle::stdin()
        .and_then(|handle| handle.as_file().metadata())
        .is_ok_and(|meta| meta.file_type().is_fifo() || meta.file_type().is_socket())
}

#[cfg(not(unix))]
fn stdin_is_pipe() -> bool {
    false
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
        Ok(entry) => Some(entry),
        Err(_) if instance_path.is_some() => None,
        Err(err) => return Err(err),
    };
    let instance = instance_path
        .map(|path| {
            read_instance(path).map(|data| {
                let source = if config::is_stream(path) {
                    "标准输入".into()
                } else {
                    path.to_string_lossy()
                };
                (source, data)
            })
        })
        .transpose()?;
    logger.debug(&format!(
        "已载入默认清单：低版本 {}，高版本 {} 项；实例 CSV {} 条记录",
        low.map_or_else(
            || "未收录".into(),
            |entry| format!("{} 项", entry.defaults.len())
        ),
        high.defaults.len(),
        instance.as_ref().map_or(0, |(_, data)| data.rows.len())
    ))?;
    Ok(report::render(
        low.map(|entry| report::Version {
            number: entry.number,
            source: entry.source,
            defaults: entry.defaults,
        }),
        report::Version {
            number: high.number,
            source: high.source,
            defaults: high.defaults,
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

fn review(settings: &config::Settings, logger: &mut logging::Logger) -> Result<(), Failure> {
    let low = settings
        .low_version
        .as_deref()
        .ok_or_else(|| Failure::Usage("缺少 --low-version 或配置项 low_version".into()))?;
    let high = settings
        .high_version
        .as_deref()
        .ok_or_else(|| Failure::Usage("缺少 --high-version 或配置项 high_version".into()))?;
    let started = Instant::now();
    logger.info(&format!("开始升级评审 {low} → {high}"))?;
    let report = compare(low, high, settings.instance.as_deref(), logger)?;
    output::write_report(settings.output.as_deref(), &report)?;
    let destination = settings
        .output
        .as_deref()
        .map_or_else(|| "标准输出".into(), |path| path.display().to_string());
    logger
        .info(&format!(
            "报告已写入{destination}，耗时 {} ms",
            started.elapsed().as_millis()
        ))
        .map_err(Failure::from)
}

fn run(args: Args) -> Result<(), Failure> {
    if let Some(shell) = args.completions {
        let script = match shell {
            Shell::Bash => include_str!("../completions/dm-upgrade-remind.bash"),
            Shell::Zsh => include_str!("../completions/_dm-upgrade-remind"),
        };
        return output::write_report(None, script);
    }
    if args.dameng_plugin_info {
        let metadata = toml::toml! {
            api_version = 1
            id = "dm-upgrade-remind"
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

    if let Some(number) = args.record_version {
        let build = releases::parse(&number).map_err(Failure::Usage)?;
        let message = releases::record(&manager::plugin_data_dir()?, build, number.trim())?;
        return output::write_report(None, &message);
    }
    if args.list_known_versions {
        let list = releases::list(&manager::plugin_data_dir()?)?;
        return output::write_report(None, &list);
    }

    if args.install_data {
        let path = manager::install_data()?;
        return output::write_report(None, &format!("{}\n", path.display()));
    }
    let config_path = manager::review_config(args.config)?;
    let mut settings = config::resolve(args.settings, config_path.as_deref())?;
    if settings.instance.is_none() && stdin_is_pipe() {
        settings.instance = Some(PathBuf::from("-"));
    }
    if settings.output.as_deref().is_some_and(config::is_stream) {
        settings.output = None;
    }
    output::check_paths(
        config_path
            .as_deref()
            .or(Some(Path::new(config::DEFAULT_CONFIG))),
        settings.instance.as_deref(),
        settings.output.as_deref(),
        settings.log_file.as_deref(),
    )?;
    let mut logger = logging::Logger::open(settings.log_level, settings.log_file.as_deref())?;
    let result = review(&settings, &mut logger);
    if let Err(Failure::Runtime(error) | Failure::Usage(error)) = &result
        && settings.log_file.is_some()
    {
        logger
            .error(error)
            .map_err(|log_error| format!("{error}（{log_error}）"))?;
    }
    result
}

fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(message) => {
            if let Err(err) = message.print()
                && !message.use_stderr()
            {
                return Failure::stdout(err).exit();
            }
            return ExitCode::from(message.exit_code() as u8);
        }
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => error.exit(),
    }
}
