# dm-database-upgrade-remind · 达梦数据库升级参数评审

[![CI](https://github.com/guangl/dm-database-upgrade-remind/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/guangl/dm-database-upgrade-remind/actions/workflows/ci.yml) · [![最新发行版](https://img.shields.io/github/v/release/guangl/dm-database-upgrade-remind)](https://github.com/guangl/dm-database-upgrade-remind/releases/latest)

选择两个已收录的达梦版本，即可在本地生成可搜索的 HTML 升级评审报告，也支持 Markdown。版本默认参数随可执行文件发布，运行时无需连接数据库或下载数据。对照实例时，可提供实例采集包或已有的 `V$DM_INI` CSV。

[项目首页（GitHub Pages）](https://guangl.github.io/dm-database-upgrade-remind/) · [下载发行包](https://github.com/guangl/dm-database-upgrade-remind/releases) · [更新日志](CHANGELOG.md)

- [报错与排障手册](docs/troubleshooting.md)按退出码和报错原文列出原因、处理步骤及验收方法。
- [命令与参数参考](docs/cli.md)包含全部选项、配置优先级、管道用法、Bash/Zsh 补全、退出码和 `dm-cli` 插件管理命令。
- [GitHub 仓库与发布指南](docs/github.md)包含源码提交流程、CI 检查、标签发布、发行包下载与校验。

项目首页可直接选择源基线版本和目标基线版本，点击四类差异数字查看参数，在两列中对照默认值、取值含义和来源。复制「本次对比链接」可分享当前构建、差异类别与筛选条件。展开「查全部参数」可按完整参数名查询（忽略大小写），不受差异筛选影响。例如查 `MEMORY_LEAK_CHECK`，两侧均为 `0`，标为「默认值相同」；「两侧均未收录」表示两个清单都没有这个名称，不表示默认值是 SQL NULL。

## 首次使用

从[发行版](https://github.com/guangl/dm-database-upgrade-remind/releases)下载对应平台的压缩包，[校验](docs/github.md#下载校验和使用)并解压。在解压目录运行以下命令。v0.1.3 及更早发行包中的程序名为 `dm-upgrade-remind`。

```sh
./dm-database-upgrade-remind compare 8.1.4.80 8.1.4.116
```

终端会列出变化参数和验证建议。需要完整报告时，在命令末尾加 `-o review.html`。用浏览器打开 `review.html`，点击差异类别即可筛选，可输入参数名或中文用途查询。点击参数名可展开说明，查看取值含义和出处。整份报告可离线打开。Windows PowerShell 中使用 `.\dm-database-upgrade-remind.exe`。需要 Markdown 时，将输出文件名改为 `review.md`。

## 升级前确认，升级后验收

在同一实例升级前后各采集一次。下列命令使用当前源码构建的 CLI。

```sh
python3 scripts/collect_defaults.py --instance --host db --user reader -o before.dmbundle
dm-database-upgrade-remind compare --from before.dmbundle --to 8.1.4.116 -o review.html --checklist plan.toml
# 在 plan.toml 填写每项 expected_run，记录需要回归的业务用例。
# 升级完成后执行
python3 scripts/collect_defaults.py --instance --host db --user reader -o after.dmbundle
dm-database-upgrade-remind verify --checklist plan.toml --from after.dmbundle -o acceptance.md
```

报告首页按实例列出待办，运行值与文件值冲突的参数排在前面。验收采用 DBA 填写的期望运行值，可保留旧值。用例的验证结果单独记录。[清单字段、示例和退出码](docs/cli.md#升级后验收)

如果只有升级前后的两个实例包，也可以直接核对两次采集之间哪些参数发生了变化。

```sh
dm-database-upgrade-remind diff --before before.dmbundle --after after.dmbundle -o drift.md
```

例如，升级后 `CAST_DIGIT_MODE` 的运行值仍为 `1`，文件值却从 `1` 变为 `0`。报告列出两次采集的值，DBA 可以在下次重启前核对这项配置是否符合变更计划。[实例包对比用法](docs/cli.md#对比两次实例采集)

## 安装独立命令

在仓库根目录执行 `cargo install --path . --locked --bin dm-database-upgrade-remind`，随后即可比较内置版本。

```sh
dm-database-upgrade-remind list
dm-database-upgrade-remind compare 8.1.4.80 8.1.4.116 -o review.md
```

仅登记版本时使用 `dm-database-upgrade-remind add "$build"`。该程序可通过支持命名空间的管理器执行 `dm-cli install ./target/release/dm-database-upgrade-remind` 注册为`@guangl/dm-database-upgrade-remind` 插件。

插件标识采用 `@作者名/插件名`。本项目的标识是 `@guangl/dm-database-upgrade-remind`，独立终端命令是 `dm-database-upgrade-remind`。使用 `dm 0.2.2` 时，可在解压目录执行 `dm install ./dm-database-upgrade-remind`，再运行 `dm @guangl/dm-database-upgrade-remind --version` 核对安装结果。安装到支持命名空间与动态补全的 `dm` 宿主后，使用 `dm @guangl/dm-database-upgrade-remind` 即可通过宿主补全插件参数。[安装与启用](docs/cli.md#通过-dm-使用插件补全)

交互式 Shell 支持 Bash 和 Zsh，可在终端按 Tab 补全子命令、构建号和文件路径。[启用补全](docs/cli.md#bash-和-zsh-补全)

## 构建和运行

开发时可用下文的 `cargo run --locked --` 命令。生成独立可执行文件后，可将它复制到工作目录或 PATH 中使用。

```sh
cargo build --release --locked
./target/release/dm-database-upgrade-remind --version
./target/release/dm-database-upgrade-remind --help
```

## 接入 dameng_cli

以下管理命令要求宿主支持带命名空间的 ID。插件 ID 为 `@guangl/dm-database-upgrade-remind`，管理器通过 `--dameng-plugin-info` 离线读取插件信息。插件版本跟随本项目的 Cargo 包版本。

```sh
cargo build --release --locked
dm-cli install ./target/release/dm-database-upgrade-remind
dm-cli show @guangl/dm-database-upgrade-remind
```

如果管理器中已有旧插件记录，请先安装并验证新 ID，再移除旧记录。具体命令见[旧插件迁移](docs/cli.md#迁移旧插件)。

运行评审时直接调用 `./target/release/dm-database-upgrade-remind`，参数与下文相同。保留安装时使用的可执行文件路径，后续在该路径放入更高版本的程序后，可用 `dm-cli update` 检查，再用 `dm-cli upgrade @guangl/dm-database-upgrade-remind` 升级。

## dm-cli 目录

使用支持 `config --path` 的管理器，可直接查找已安装的程序并部署 SQL 资料库。

```sh
plugin=$(dm-cli show @guangl/dm-database-upgrade-remind --path)
"$plugin" --install-data
duckdb -readonly "$(dm-cli config --path data)/@guangl/dm-database-upgrade-remind/versions.duckdb"
```

默认全局配置为 `~/.config/dm-cli/@guangl/dm-database-upgrade-remind/config.toml`，默认 SQL 资料库为 `~/.local/share/dm-cli/data/@guangl/dm-database-upgrade-remind/versions.duckdb`。版本评审仍使用内置清单，无需先部署 SQL 资料库。如果已部署旧版 DuckDB 快照，可指定新的绝对目录并运行 `DM_PLUGIN_DATA_DIR=/path/to/new-data dm-database-upgrade-remind --install-data`，在新路径查询四段版本号。已有文件与内置快照内容不同时，安装命令会保留原文件。

## 选择版本

在项目目录运行以下命令，查看内置的四段基线版本号。

```sh
cargo run --locked -- --list-versions
```

登记、导入、比较和验收都使用四段基线版本号，例如 `8.1.4.116`。已有配置、采集包和验收清单中的完整构建号会自动归入相应基线。同一基线下，来源不同且内容冲突的默认参数清单会提示冲突并保留原文件。

```sh
low='8.1.4.80'
high='8.1.4.116'
cargo run --locked -- --low-version "$low" --high-version "$high" --output review.md
```

报告开头汇总四类差异，优先列出默认值变化的参数，再列出仅目标清单有、仅源清单有和默认值待核实的参数。版本与来源表记录两个构建的出处。待核实项区分单侧缺值和两侧缺值，单侧缺值时保留另一侧的已知默认值。仅低版本清单有的参数，仍需结合版本说明核实是否废弃或改名。

交互终端运行 `dm-database-upgrade-remind list` 可查看每个基线版本的收录情况，并复制待导入版本旁的命令。需要收录新构建时，可在装有 dmPython 的机器上运行 [只读采集脚本](scripts/collect_defaults.py)，再用 `dm-database-upgrade-remind import --bundle defaults.dmbundle` 导入。已有 CSV 时，可用 `dm-database-upgrade-remind import "$build" defaults.csv --source-counts 总数,唯一参数名数,NULL数` 核对源库采集统计。未提供统计的本地清单会在报告中标记为「清单完整性未核实」。[导出 SQL 与导入用法](docs/cli.md#导入一个构建的默认参数)

## 对照实例

在装有 dmPython 的机器上执行一次只读采集，随后可以离线比较多个目标版本。

```sh
python3 scripts/collect_defaults.py --instance --host db --user reader -o prod.dmbundle
dm-database-upgrade-remind compare --from prod.dmbundle --to 8.1.4.116
```

工具从包中读取源基线版本号。实例对照优先展示运行值与文件值不同、运行值偏离目标默认值及资料缺失的行。点开「与目标一致」可查看其余记录。

加上源实例 CSV 后，每个默认值变化的参数都会在同一行并列显示两个版本的默认值和实例导出值。CSV 缺少该参数时显示「实例未导出此参数」。

```sh
cargo run --locked -- --low-version "$low" --high-version "$high" \
  --instance instance.csv --output instance-review.md
```

CSV 使用带表头的 UTF-8 编码，可带 BOM。参数名列为 `PARA_NAME` 或 `NAME`，两者选一。同一文件内参数名须唯一。其余列至少保留一列，报告保留这些列的原名和顺序。以下为格式示例。

```csv
PARA_NAME,PARA_VALUE,FILE_VALUE
COMPATIBLE_MODE,2,2
```

目标版本须有内置或本地导入的清单。源实例的版本尚未收录时，仍可用源基线版本号和 CSV 对照目标，此时只生成实例对照表，低版本默认值标为「待核实」。

同一参数即使在实例中已经调到了目标默认值，只要两个版本的默认值不同，仍会进入版本差异清单。反过来，实例单独调过的参数不会因此成为版本差异。清单供 DBA 选择升级验证项，不推断升级后的实例生效值，也不生成改参指令。

## 配置、日志和报告文件

经常评审同一对版本时，可复制随项目提供的[配置示例](config.example.toml)。示例已经选好两个内置版本。

```sh
cp config.example.toml my-review.toml
cargo run --locked -- --config my-review.toml --output review.md --log-file review.log
```

未指定 `--config` 时，评审命令先查找当前目录的 `dm-database-upgrade-remind.toml`，再查找管理器配置目录中的同名文件。命令行选项优先于同名配置项。配置文件内的相对路径以配置所在目录为起点，命令行提供的相对路径以当前目录为起点。`--list-versions` 可独立使用。

| 配置项 | 命令行选项 | 用途 |
| --- | --- | --- |
| `low_version`、`high_version` | `--low-version`、`--high-version` | 指定四段基线版本号 |
| `from` | `--from` | 读取带有源基线版本号的实例采集包 |
| `instance` | `--instance` | 可选，读取实例导出 CSV |
| `output` | `--output` | 将完整报告写入指定文件，成功时原子替换已有报告。终端默认显示摘要，重定向或管道输出完整 Markdown |
| `log_file` | `--log-file` | 将日志追加到指定文件，默认输出到 stderr |
| `log_level` | `--log-level` | 可选 `error`、`info`、`debug`。指定日志文件时默认为 `info`，其余情况下默认为 `error` |

`info` 记录评审版本、报告去向和耗时，`debug` 还记录载入的参数和实例记录数量。运行失败时命令返回非零退出码，并在 stderr 显示原因。建议将评审结果写入文件时使用 `--output`，这样输入校验失败时仍能保留上一次报告。报告和日志的父目录须已存在。

系统 I/O 故障会显示项目码、原生错误号和处理建议，例如 `DMR-IO-002` 表示目标卷空间不足。运行错误会写入已打开的评审日志，或在 stderr 提示独立错误日志的路径。

## 内置清单的来源

想用 SQL 选版本、查单个参数或汇总差异，可以直接打开仓库中的 [DuckDB 参数库](catalogs/versions.duckdb)。例如，比较下列两个构建时，`compare_versions` 会返回 19 项仅高版本有、3 项仅低版本有、2 项默认值已变和 42 项待核实。[查询示例与新增版本步骤](catalogs/README.md#用-duckdb-查询版本和参数)

每个构建的存档 CSV 和 `catalogs/versions.csv` 是数据正本。DuckDB 文件保存已校验的查询快照。Rust 构建脚本从同一批记录生成按参数名排序的静态表，CLI 可离线独立运行。

当前收录 HWarm 64 位企业版 8.1.4.80 Pack24（830 个参数）和 8.1.4.116 Pack6（846 个参数）。两个版本的完整构建标识、发行包校验值和采集记录见[内置清单来源](catalogs/README.md)。

用对应构建创建独立实例后，核对版本并读取以下字段；保留每个参数的记录，将 SQL NULL 标为「待核实」。源实例 CSV 中即使包含同名列，也只在实例对照表中展示。[达梦官方字段定义](https://eco.dameng.com/document/dm/zh-cn/pm/dm8-admin-manual-appendix2.html)

```sql
SELECT * FROM V$VERSION;
SELECT PARA_NAME, DEFAULT_VALUE FROM V$DM_INI ORDER BY PARA_NAME;
```

## 测试与覆盖率

安装 Rust、`cargo-llvm-cov` 和对应工具链的 LLVM 工具后，执行以下命令。行覆盖率低于 95% 时检查失败。

```sh
cargo test --locked
cargo llvm-cov --locked --all-targets --fail-under-lines 95
```

## 参与项目

遇到问题或希望收录新的达梦构建，可[选择反馈类型](https://github.com/guangl/dm-database-upgrade-remind/issues/new/choose)。提交代码、文档和参数清单前，请阅读[贡献指南](https://github.com/guangl/dm-database-upgrade-remind/blob/main/CONTRIBUTING.md)与[行为准则](https://github.com/guangl/dm-database-upgrade-remind/blob/main/CODE_OF_CONDUCT.md)。安全问题请按[私下报告说明](https://github.com/guangl/dm-database-upgrade-remind/blob/main/SECURITY.md)联系维护者。
