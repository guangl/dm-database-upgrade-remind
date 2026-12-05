# 更新日志

这里记录 dm-database-upgrade-remind 的用户可见变更。版本号跟随 Cargo 包，达梦数据库基线版本号用于标识参数清单。

## 未发布 · v1.0.0

- 网页保留四类差异筛选，新增「查全部参数」：按完整参数名对照两份清单，区分已知值相同、默认值待核实与两侧均未收录。
- 网页与 Rust 离线 HTML 报告按同一份出处清单匹配构建专属说明。正式默认参数清单仍为原有两份。

- 加快带实例参数的终端评审摘要和 HTML 导出。多个本地版本共存时，`list --details` 只扫描一次清单目录。

- 版本登记、采集、比较和升级验收统一使用四段基线号，例如 `8.1.4.116`。旧配置和采集包里的完整构建号仍可读取，采集无需提供 Pack。

- 新增 `diff --before before.dmbundle --after after.dmbundle`，可离线核对两次实例采集的运行值、文件值和参数增减。用 `-o drift.md` 保存报告，脚本可用 `--exit-code` 检测差异。

## [0.1.4](https://github.com/guangl/dm-database-upgrade-remind/releases/tag/v0.1.4) · 2026-12-03

- 系统 I/O 错误现在显示错误码和处理建议，失败日志可用于排查。
- 仓库、Cargo 包、命令及发行包统一使用 `dm-database-upgrade-remind`。插件 ID 为 `@guangl/dm-database-upgrade-remind`。[旧插件迁移说明](docs/cli.md#迁移旧插件)

- Release 仅上传四个平台的压缩包。手动下载时，可用 GitHub 为每个附件提供的 SHA-256 校验文件完整性。

## [0.1.3](https://github.com/guangl/dm-database-upgrade-remind/releases/tag/v0.1.3) · 2026-12-02

- 升级评审首页及终端摘要新增实例待办，附触发依据和演练建议。用 `compare --checklist plan.toml` 记录 DBA 期望值，升级后用 `verify --checklist plan.toml --from after.dmbundle` 核对构建与实际运行值，分别记录参数验收与业务回归结果。

## [0.1.2](https://github.com/guangl/dm-database-upgrade-remind/releases/tag/v0.1.2) · 2026-12-02

### 升级预检与报告

- 运行 `upgrade-remind compare 8.1.4.80 8.1.4.116` 即可在终端查看差异数量、变化参数和验证建议。四段版本号匹配多个构建时会列出候选，报告保留完整构建号。
- 用 `-o review.html` 保存可离线筛选、搜索和展开参数说明的网页报告，也可输出 Markdown。报告汇总四类差异，区分单侧与两侧缺值，并提示清单完整性。
- 用 `collect_defaults.py --instance` 采集源实例构建号、运行值和文件值，再用 `compare --from prod.dmbundle --to 8.1.4.116` 离线评审。已有 CSV 可用 `-i` 对照。默认值变化行显示实例值，实例表优先列出需要验证的行，与目标默认值一致的行折叠展示。
- 项目首页支持直接比较两个内置构建，查看取值含义与来源，并分享当前筛选结果。手册提供终端预检、实例包和 CSV 示例。[在线对比与手册](https://guangl.github.io/dm-database-upgrade-remind/)

### 版本清单与采集

- `add` 可登记完整构建号并按版别去重。`list` 在终端显示可比较状态、参数数、平台和完整性，仅登记的构建附带导入命令。脚本可用 `list --details`。
- 只读采集脚本可生成含源库统计的默认参数包，通过 `import --bundle FILE` 导入。已有 CSV 可用 `import BUILD CSV` 导入，或用 `import BUILD` 从标准输入读取。`--source-counts` 可核对或补录行数、唯一参数名数和 NULL 数。

### 命令行、插件与发行包

- 新增独立命令 `upgrade-remind` 和 `compare`、`list`、`add`、`import` 子命令。也可使用 `--record-version`、`--list-known-versions` 和 `--import-defaults` 管理清单。
- `compare` 支持配置、日志及 `-c/-i/-o` 短选项。管道、重定向及 `-o -` 输出完整 Markdown。缺少必填版本号时返回 2，Unix 下游提前关闭时返回 141。
- 插件标识更新为 `@guangl/upgrade-remind`。Bash 和 Zsh 可通过 `--completions` 补全子命令、已知构建号、选项和路径；支持命名空间与动态补全的 `dm` 宿主也可补全插件参数。[旧插件迁移说明](docs/cli.md#迁移旧插件)
- 新增 Linux ARM64 静态 musl 包，与 Linux x86_64、macOS Apple Silicon、Windows x64 包一同发布，并提供 `SHA256SUMS`。

## [0.1.1](https://github.com/guangl/dm-database-upgrade-remind/releases/tag/v0.1.1) · 2026-12-01

- 发布包增加更新日志，README 提供首次使用指引和反馈入口。此版沿用 0.1.0 的两个内置参数清单。

## [0.1.0](https://github.com/guangl/dm-database-upgrade-remind/releases/tag/v0.1.0) · 2026-12-01

- 支持离线比对两个达梦构建的默认参数，生成 Markdown 评审报告。提供源实例的 `V$DM_INI` CSV 时，可同时核对实例参数。
- 收录 HWarm 64 位企业版 8.1.4.80 Pack24 和 8.1.4.116 Pack6 的参数清单，并提供 DuckDB 快照供 SQL 查询。
- 统一可执行文件名、Cargo 包名和 dm-cli 插件 ID 为 `dm-upgrade-remind`。已有旧插件记录的用户可按[迁移说明](docs/cli.md#迁移旧插件)更新。
- 支持从 dm-cli 配置目录加载全局配置，并通过 `--install-data` 将 DuckDB 快照部署至管理器的数据目录。
