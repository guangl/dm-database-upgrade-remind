mod commands;
mod review;
mod source;

use crate::{Failure, completion, config, defaults, logging, manager, output};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use clap_complete::engine::ArgValueCompleter;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Clone, Copy, clap::ValueEnum)]
enum Shell {
    Bash,
    Zsh,
}

#[derive(Subcommand)]
enum Action {
    /// 对照两次实例采集的实际运行值和文件值，列出变化及仅单侧出现的参数
    Diff {
        /// 前次实例采集包，可用 - 读取标准输入
        #[arg(long, value_name = "BUNDLE")]
        before: PathBuf,
        /// 后次实例采集包，可用 - 读取标准输入
        #[arg(long, value_name = "BUNDLE")]
        after: PathBuf,
        /// 保存 Markdown 差异报告，默认写入标准输出
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// 生成报告后，有参数差异时返回 3，无差异时返回 0
        #[arg(long)]
        exit_code: bool,
    },
    /// 从采集文件导入，或为指定基线版本导入默认参数 CSV（- 表示标准输入）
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
    /// 登记基线版本号
    Add {
        #[arg(add = ArgValueCompleter::new(completion::builds))]
        build: String,
    },
    /// 列出所有已知基线版本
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
    /// 列出内置清单的基线版本号，每行一个
    #[arg(long, exclusive = true)]
    list_versions: bool,
    /// 登记达梦基线版本号，按四段数字比较并去重
    #[arg(long, exclusive = true, value_name = "BUILD", add = ArgValueCompleter::new(completion::builds))]
    record_version: Option<String>,
    /// 导入一个基线版本的默认参数 CSV（- 表示标准输入）
    #[arg(long, exclusive = true, num_args = 2, value_names = ["BUILD", "CSV"])]
    import_defaults: Option<Vec<String>>,
    /// 列出内置和手动登记的已知基线版本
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

pub(crate) fn command() -> clap::Command {
    Args::command()
}

impl Args {
    fn run(self, error_log: &mut Option<logging::Logger>) -> Result<(), Failure> {
        if let Some(shell) = self.completions {
            return output::stdout(commands::completion_script(shell));
        }
        if self.dameng_plugin_info {
            return output::stdout(&commands::plugin_metadata());
        }
        if self.list_versions {
            return commands::list_builtin();
        }
        if self.install_data {
            let path = manager::install_data()?;
            return output::stdout(&format!("{}\n", path.display()));
        }
        if let Some(values) = self.import_defaults {
            // clap requires exactly BUILD and CSV for the legacy spelling.
            return commands::import(Some(&values[0]), Path::new(&values[1]), None);
        }
        if let Some(build) = self.record_version {
            return commands::add(&build);
        }
        if self.list_known_versions {
            return commands::list(false);
        }

        let options = match self.action {
            Some(Action::Diff {
                before,
                after,
                output,
                exit_code,
            }) => return commands::diff(&before, &after, output.as_deref(), exit_code),
            Some(Action::Import {
                build,
                csv,
                bundle,
                source_counts,
            }) => {
                let path = bundle
                    .as_deref()
                    .or(csv.as_deref())
                    .unwrap_or(Path::new("-"));
                return commands::import(build.as_deref(), path, source_counts);
            }
            Some(Action::Verify {
                checklist,
                from,
                output,
            }) => {
                return commands::verify(&checklist, &from, output.as_deref());
            }
            Some(Action::Add { build }) => return commands::add(&build),
            Some(Action::List { details }) => {
                return commands::list(details || io::stdout().is_terminal());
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
            None => self.review,
        };
        review::run(options, error_log)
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
    let parsed = command()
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
    match args.run(&mut error_log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => error.exit(error_log.as_mut()),
    }
}
