mod catalog;
mod checklist;
mod completion;
mod config;
mod defaults;
mod diagnostic;
mod html;
mod input;
mod logging;
mod manager;
mod output;
mod releases;
mod report;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use clap_complete::engine::ArgValueCompleter;
use std::fs::File;
use std::io::{self, IsTerminal, Write};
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
    Incomplete,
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
            Self::Runtime(format!("输出失败：{}", crate::diagnostic::io_error(&err)))
        }
    }

    fn exit(self, logger: Option<&mut logging::Logger>) -> ExitCode {
        let (code, mut message) = match self {
            Self::Usage(message) => (2, message),
            Self::Runtime(message) => (1, message),
            Self::Incomplete => return ExitCode::from(3),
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

#[derive(Subcommand)]
enum Action {
    /// 从采集文件导入，或为指定构建导入默认参数 CSV（- 表示标准输入）
    Import {
        #[arg(required_unless_present = "bundle", add = ArgValueCompleter::new(completion::builds))]
        build: Option<String>,
        /// CSV 路径，省略或使用 - 时读取标准输入
        csv: Option<PathBuf>,
        /// 直接读取 collect_defaults.py 生成的采集文件（- 表示标准输入）
        #[arg(long, value_name = "FILE", conflicts_with_all = ["build", "csv", "source_counts"])]
        bundle: Option<PathBuf>,
        /// 核对源库采集统计，依次为参数总数、唯一参数名数和默认值为 NULL 的数量
        #[arg(long, value_name = "TOTAL,UNIQUE,NULLS")]
        source_counts: Option<defaults::Counts>,
    },
    /// 使用升级后的实例包逐项核对验收清单，向标准输出写 Markdown
    Verify {
        /// compare --checklist 生成并由 DBA 填写的清单
        #[arg(long)]
        checklist: PathBuf,
        /// 升级后的实例采集包，- 表示标准输入
        #[arg(long)]
        from: PathBuf,
        /// 保存 Markdown 验收报告，默认写入标准输出
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// 登记完整构建号
    Add {
        #[arg(add = ArgValueCompleter::new(completion::builds))]
        build: String,
    },
    /// 列出所有已知构建
    List {
        /// 显示清单状态、参数数、平台和完整性（交互终端默认显示）
        #[arg(long)]
        details: bool,
    },
    /// 比较两个版本或用实例包预检，终端显示摘要，可保存完整报告
    Compare {
        #[arg(conflicts_with_all = ["low_version", "from"], add = ArgValueCompleter::new(completion::builds))]
        low: Option<String>,
        #[arg(conflicts_with = "high_version", add = ArgValueCompleter::new(completion::builds))]
        high: Option<String>,
        #[command(flatten)]
        review: ReviewOptions,
    },
}

#[derive(Parser)]
#[command(
    version,
    args_conflicts_with_subcommands = true,
    about = "离线比对达梦版本默认值，可对照实例采集包或 CSV，查看摘要或保存完整报告"
)]
struct Args {
    #[command(subcommand)]
    action: Option<Action>,
    /// 输出 dm-cli 插件管理器需要的 TOML 元数据
    #[arg(long, exclusive = true)]
    dameng_plugin_info: bool,
    /// 列出内置清单的完整版本号，每行一个
    #[arg(long, exclusive = true)]
    list_versions: bool,
    /// 手动登记达梦完整构建号，与同版别的已知构建比较并去重
    #[arg(long, exclusive = true, value_name = "BUILD", add = ArgValueCompleter::new(completion::builds))]
    record_version: Option<String>,
    /// 导入一个构建的默认参数 CSV（- 表示标准输入）
    #[arg(long, exclusive = true, num_args = 2, value_names = ["BUILD", "CSV"])]
    import_defaults: Option<Vec<String>>,
    /// 列出内置和手动登记的已知构建
    #[arg(long, exclusive = true)]
    list_known_versions: bool,
    /// 将内置 DuckDB 参数库安装到 dm-cli 数据目录，并显示安装路径
    #[arg(long, exclusive = true)]
    install_data: bool,
    /// 输出 Bash 或 Zsh 补全脚本
    #[arg(long, value_enum, exclusive = true)]
    completions: Option<Shell>,
    #[command(flatten)]
    review: ReviewOptions,
}

#[derive(clap::Args)]
struct ReviewOptions {
    /// 指定 TOML 配置，默认依次查找当前目录、dm-cli 配置目录
    #[arg(short, long)]
    config: Option<PathBuf>,
    #[command(flatten)]
    settings: config::Settings,
}

fn read_source<T>(
    path: &Path,
    parse: impl FnOnce(Box<dyn io::Read>) -> Result<T, String>,
) -> Result<T, String> {
    if config::is_stream(path) {
        return parse(Box::new(io::stdin().lock()))
            .map_err(|err| format!("读取标准输入失败：{err}"));
    }
    let file = File::open(path).map_err(|err| {
        format!(
            "无法打开 {}：{}",
            path.display(),
            crate::diagnostic::io_error(&err)
        )
    })?;
    parse(Box::new(file)).map_err(|err| format!("读取 {} 失败：{err}", path.display()))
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
    instance: Option<report::InstanceExport<'_>>,
    html: bool,
    logger: &mut logging::Logger,
) -> Result<(String, String, checklist::Checklist), Failure> {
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
    let high = defaults::find(&high_build)?.ok_or_else(|| missing(&high_number))?;
    let low = defaults::find(&low_build)?;
    if low.is_none() && instance.is_none() {
        return Err(missing(&low_number).into());
    }
    let high_entries = high.entries();
    let low_entries = low.as_ref().map(defaults::Snapshot::entries);
    logger.debug(&format!(
        "已载入默认清单：低版本 {}，高版本 {} 项；实例 CSV {} 条记录",
        low_entries
            .as_ref()
            .map_or_else(|| "未收录".into(), |entry| format!("{} 项", entry.len())),
        high_entries.len(),
        instance.as_ref().map_or(0, |export| export.data.rows.len())
    ))?;
    let low_source = low.as_ref().map(defaults::Snapshot::source);
    Ok(report::render(
        low_entries
            .as_deref()
            .zip(low_source.as_deref())
            .map(|(defaults, source)| report::Version {
                number: &low_number,
                verified: low.as_ref().is_some_and(defaults::Snapshot::verified),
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
            ..export
        }),
        html,
    ))
}

fn review(settings: &config::Settings, logger: &mut logging::Logger) -> Result<(), Failure> {
    let started = Instant::now();
    let high = settings.high_version.as_deref().ok_or_else(|| {
        Failure::Usage(
            "请指定源版本 --low-version 或实例包 --from，以及目标版本 --to 或 --high-version"
                .into(),
        )
    })?;
    let (low, instance) = if let Some(path) = &settings.from {
        let (build, data) = read_source(path, input::instance_bundle)?;
        (build, Some((path, data)))
    } else {
        let low = settings.low_version.as_deref().ok_or_else(|| {
            Failure::Usage("缺少 --low-version、配置项 low_version 或 --from 实例采集包".into())
        })?;
        let data = settings
            .instance
            .as_ref()
            .map(|path| read_source(path, input::instance).map(|data| (path, data)))
            .transpose()?;
        (low.to_owned(), data)
    };
    logger.info(&format!("开始升级评审 {low} → {high}"))?;
    let html = settings
        .output
        .as_deref()
        .and_then(Path::extension)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"));
    let source = instance.as_ref().map(|(path, _)| {
        if config::is_stream(path) {
            "标准输入".into()
        } else {
            path.to_string_lossy()
        }
    });
    let (report, summary, checklist) = compare(
        &low,
        high,
        instance
            .as_ref()
            .zip(source.as_deref())
            .map(|((_, data), source)| report::InstanceExport {
                label: if settings.from.is_some() {
                    "源实例采集包"
                } else {
                    "源实例 CSV"
                },
                version: &low,
                source,
                data,
            }),
        html,
        logger,
    )?;
    let path = settings.output.as_deref().filter(|p| !config::is_stream(p));
    let destination = if settings.output.is_none() && io::stdout().is_terminal() {
        output::write_report(
            None,
            &format!("{summary}\n完整报告可用 -o review.html 保存。\n"),
        )?;
        "终端摘要".into()
    } else {
        output::write_report(path, &report)?;
        if let Some(path) = path
            && io::stderr().is_terminal()
        {
            let _ = writeln!(
                io::stderr().lock(),
                "{summary}\n报告已保存到 {}",
                path.display()
            );
        }
        path.map_or_else(|| "标准输出".to_owned(), |p| p.display().to_string())
    };
    if let Some(plan_path) = &settings.checklist {
        output::create_checklist(plan_path, &checklist.template()?)?;
    }
    logger
        .info(&format!(
            "报告已写入{destination}，耗时 {} ms",
            started.elapsed().as_millis()
        ))
        .map_err(Failure::from)
}

fn run(args: Args, error_log: &mut Option<logging::Logger>) -> Result<(), Failure> {
    if let Some(shell) = args.completions {
        let script = match shell {
            Shell::Bash => include_str!("../completions/dm-database-upgrade-remind.bash"),
            Shell::Zsh => include_str!("../completions/_dm-database-upgrade-remind"),
        };
        return output::write_report(None, script);
    }
    if args.dameng_plugin_info {
        let metadata = toml::toml! {
            api_version = 1
            id = (manager::PLUGIN_ID)
            name = (env!("CARGO_PKG_NAME"))
            description = (env!("CARGO_PKG_DESCRIPTION"))
            version = (env!("CARGO_PKG_VERSION"))
            [completions]
            bash = (include_str!("../completions/dm-database-upgrade-remind.bash"))
            zsh = (include_str!("../completions/_dm-database-upgrade-remind"))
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

    let action = if let Some(values) = args.import_defaults {
        let mut values = values.into_iter();
        Some(Action::Import {
            build: values.next(),
            bundle: None,
            source_counts: None,
            csv: values.next().map(PathBuf::from),
        })
    } else if let Some(build) = args.record_version {
        Some(Action::Add { build })
    } else if args.list_known_versions {
        Some(Action::List { details: false })
    } else {
        args.action
    };
    let review_options = match action {
        Some(Action::Import {
            build,
            csv,
            source_counts,
            bundle,
        }) => {
            let build = build
                .as_deref()
                .map(releases::parse)
                .transpose()
                .map_err(Failure::Usage)?;
            let path = bundle
                .as_deref()
                .or(csv.as_deref())
                .unwrap_or(Path::new("-"));
            let input: Box<dyn io::Read> = if config::is_stream(path) {
                Box::new(io::stdin().lock())
            } else {
                Box::new(File::open(path).map_err(|err| {
                    format!(
                        "无法打开 {}：{}",
                        path.display(),
                        crate::diagnostic::io_error(&err)
                    )
                })?)
            };
            let message = if let Some(build) = build {
                defaults::import(&build, input, source_counts)?
            } else {
                defaults::import_bundle(input)?
            };
            return output::write_report(None, &message);
        }
        Some(Action::Verify {
            checklist,
            from,
            output,
        }) => {
            let destination = output.as_deref().filter(|p| !config::is_stream(p));
            output::check_paths(Some(&checklist), Some(&from), destination, None, None)?;
            let plan_text = std::fs::read_to_string(&checklist).map_err(|e| {
                format!(
                    "读取清单 {} 失败：{}",
                    checklist.display(),
                    crate::diagnostic::io_error(&e)
                )
            })?;
            let plan: checklist::Checklist =
                toml::from_str(&plan_text).map_err(|e| format!("验收清单格式错误：{e}"))?;
            let (build, data) = read_source(&from, input::instance_bundle)?;
            let (report, complete) = plan.verify(&build, &data)?;
            output::write_report(destination, &report)?;
            return if complete {
                Ok(())
            } else {
                Err(Failure::Incomplete)
            };
        }
        Some(Action::Add { build }) => {
            let key = releases::parse(&build).map_err(Failure::Usage)?;
            let message = releases::record(&manager::plugin_data_dir()?, key, build.trim())?;
            return output::write_report(None, &message);
        }
        Some(Action::List { details }) => {
            let details = details || (!args.list_known_versions && io::stdout().is_terminal());
            let list = releases::list(&manager::plugin_data_dir()?, details)?;
            return output::write_report(None, &list);
        }
        Some(Action::Compare {
            low,
            high,
            mut review,
        }) => {
            review.settings.low_version = low.or(review.settings.low_version);
            review.settings.high_version = high.or(review.settings.high_version);
            review
        }
        None => args.review,
    };

    if args.install_data {
        let path = manager::install_data()?;
        return output::write_report(None, &format!("{}\n", path.display()));
    }
    let config_path = manager::review_config(review_options.config)?;
    let mut settings = config::resolve(review_options.settings, config_path.as_deref())?;
    if settings.from.is_none() && settings.instance.is_none() && stdin_is_pipe() {
        settings.instance = Some(PathBuf::from("-"));
    }
    let output_path = settings.output.as_deref().filter(|p| !config::is_stream(p));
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

pub fn cli(binary: &'static str) -> ExitCode {
    let mut words = std::env::args_os().skip(1);
    if words.next().as_deref() == Some(std::ffi::OsStr::new("__complete")) {
        return match completion::respond(words.collect()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => error.exit(None),
        };
    }
    let parsed = Args::command()
        .name(binary)
        .bin_name(binary)
        .try_get_matches()
        .and_then(|matches| Args::from_arg_matches(&matches));
    let args = match parsed {
        Ok(args) => args,
        Err(message) => {
            if let Err(err) = message.print()
                && !message.use_stderr()
            {
                return Failure::stdout(err).exit(None);
            }
            return ExitCode::from(message.exit_code() as u8);
        }
    };
    let mut error_log = None;
    match run(args, &mut error_log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => error.exit(error_log.as_mut()),
    }
}
