# 更新日志

这里记录 dm-upgrade-remind 的用户可见变更。版本号跟随 Cargo 包，达梦数据库构建号用于标识参数清单。

## 未发布

- 项目首页的使用手册补充了终端预检、实例采集包和已有 CSV 三种用法，说明如何查看实例关注项。[在线手册](https://guangl.github.io/dm-upgrade-remind/#manual)

- 直接在终端运行 `compare` 即可查看差异数量、变化参数及验证建议。管道、重定向及 `-o -` 仍输出完整 Markdown。
- 实例对照优先列出运行值与文件值不同、运行值偏离目标默认值和资料缺失的参数。两个实例值均与目标默认值一致的行可展开查看。
- 新增 `collect_defaults.py --instance`，一次采集完整源构建号、运行值和文件值。使用 `compare --from prod.dmbundle --to 8.1.4.116` 即可离线评审。

- 默认值变化表可直接对照实例导出值。待核实项区分单侧缺值和两侧缺值，并优先列出单侧缺值。
- 新增只读采集脚本，可用 `import --bundle FILE` 一次导入完整构建号、源库统计和默认参数。

- 比较时可输入四段短版本号，例如 `compare 8.1.4.80 8.1.4.116`。遇到多个匹配构建时列出全部候选，报告记录完整构建号。
- `import --source-counts` 支持核对源库行数、唯一参数名数及 NULL 数；支持为已有清单补录统计。
- 交互终端的 `list` 显示清单可用状态、参数数、已知平台及完整性。仅登记的构建旁附有导入命令。脚本可用 `list --details` 获取详情。
- 报告首页汇总四类差异，优先展示默认值变化，提示源或目标清单的完整性缺口。实例对照也校验源构建号格式。

- 插件正式标识统一为 `@guangl/upgrade-remind`，管理器需支持带作者命名空间的插件 ID。

- 支持通过 `dm @guangl/upgrade-remind` 使用宿主 Bash/Zsh 补全，可查询插件数据目录中的已知构建。

- Shell 支持范围为 Bash 和 Zsh，CI 用真实 Tab 键检查短命令、完整构建号与带空格的文件路径。

- `import BUILD` 可从 stdin 读取，`compare` 支持配置、实例输入、日志选项及 `-c/-i/-o`，补全支持短子命令。

- 增加可执行命令 `upgrade-remind` 和 `import`、`add`、`list`、`compare` 子命令。

- 新增 `--import-defaults BUILD CSV`，可以按完整构建号保存默认参数并用于离线升级评审。

- 新增 `--record-version` 和 `--list-known-versions`，可离线登记手动获知的达梦构建、比较版本顺序并去重。

- 增加 Linux ARM64（静态链接 musl）预编译包，随其他平台一起提供 SHA-256 校验。
- 评审支持从管道读取实例 CSV、用 `--output -` 将报告送往下游。Unix 下游关闭时返回 `141`，缺少必填版本号时返回 `2`。
- 新增 `--completions bash|zsh`，可补全命令选项、内置达梦构建号、日志级别和文件路径。

## [0.1.1](https://github.com/guangl/dm-upgrade-remind/releases/tag/v0.1.1) · 2026-12-01

- 发布包增加更新日志，README 提供首次使用指引和反馈入口。此版沿用 0.1.0 的两个内置参数清单。

## [0.1.0](https://github.com/guangl/dm-upgrade-remind/releases/tag/v0.1.0) · 2026-12-01

- 支持离线比对两个达梦构建的默认参数，生成 Markdown 评审报告。提供源实例的 `V$DM_INI` CSV 时，可同时核对实例参数。
- 收录 HWarm 64 位企业版 8.1.4.80 Pack24 和 8.1.4.116 Pack6 的参数清单，并提供 DuckDB 快照供 SQL 查询。
- 统一可执行文件名、Cargo 包名和 dm-cli 插件 ID 为 `dm-upgrade-remind`。已有旧插件记录的用户可按[迁移说明](docs/cli.md#迁移旧插件)更新。
- 支持从 dm-cli 配置目录加载全局配置，并通过 `--install-data` 将 DuckDB 快照部署至管理器的数据目录。
