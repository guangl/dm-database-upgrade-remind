# dm-database-upgrade-remind 命令参考

`dm-database-upgrade-remind` 在本地生成达梦数据库升级参数评审报告。版本默认参数随程序发布。按版本比对时可使用四段短版本号或完整构建号，要核对源实例的现状时可提供实例采集包或 CSV。

需要先了解报告怎么看，可查看[项目首页使用手册](https://guangl.github.io/dm-database-upgrade-remind/#manual)。下面的命令对应当前源码版本。

## 日常命令

```sh
dm-database-upgrade-remind add "$build"
dm-database-upgrade-remind import "$build" defaults.csv
dm-database-upgrade-remind list
dm-database-upgrade-remind compare 8.1.4.80 8.1.4.116 -o review.html
```

直接在终端运行 `compare` 时，摘要最多列出 5 个默认值变化和 3 个实例关注项。重定向、管道及显式指定 `-o -` 时输出完整 Markdown。输出文件后缀决定格式。`.html` 和 `.htm`（忽略大小写）生成可离线打开的单文件网页，其他后缀使用 Markdown。配置文件的 `output` 同样适用。在 HTML 报告中点击摘要卡片筛选类别，输入参数名或说明关键词即可查询。点击参数名可展开详情，再次点击即可收起。实例 CSV 含有 `DESCRIPTION` 列时，详情也会展示该源实例导出的说明。再次点击卡片可取消类别筛选。浏览器禁用 JavaScript 时仍可阅读完整表格。成功写入文件后，交互终端会显示评审摘要和文件路径。

交互终端的 `list` 显示完整构建号、清单状态、参数数、已知平台及完整性。已有清单的行标为「可比较」。仅登记的行给出带完整构建号的导入命令，将 defaults.csv 换为实际文件即可。重定向或管道中默认每行一个版本号，使用 `list --details` 可输出带表头的制表符分隔详情。

短版本号在内置、已导入和仅登记的构建中匹配四段数字。匹配多个构建时会列出全部候选，请指定完整构建号。报告始终记录完整构建号。登记和手工导入 CSV 时使用完整构建号。导入 CSV 时会同时登记构建号。`dm-database-upgrade-remind help import` 可查看该命令的参数。

## 从两个版本开始

以下命令从项目根目录运行。在同一终端内执行各示例以复用变量。版本号含有空格和括号，传参时要保留引号。

```sh
cargo build --release --locked
tool=./target/release/dm-database-upgrade-remind
"$tool" --list-versions

low='V8.1.4.80-Build(2025.07.28-285229)ENT Pack24'
high='V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'
"$tool" --low-version "$low" --high-version "$high" --output review.md
```

从 `--list-versions` 的输出中任选两个不同构建，按实际升级方向指定低、高版本。报告开头汇总默认值变化、仅目标清单有、仅源清单有及待核实的项数，接着列出默认值变化的参数。待核实项先列单侧缺值，并保留另一侧的已知值。两侧均缺值时只列参数名。版本与来源表保留两个构建的出处。例如，上述版本的 `CAST_DIGIT_MODE` 默认值从 `1` 变为 `0`。单侧缺项仅表明该构建的清单没有这个名称，废弃或改名需另查发行说明。[内置清单采集记录](../catalogs/README.md)

要在 SQL 中筛选参数或汇总差异，可直接查询已发布的 DuckDB 快照。版本默认值和本命令使用同一批来源数据。[列出版本与 SQL 对照](../catalogs/README.md#用-duckdb-查询版本和参数)

## 手动登记发布的构建

获知新版后，把完整构建号传给 `--record-version`。下面用已收录的构建演示，预期会显示「重复」。

```sh
"$tool" --record-version 'V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'
"$tool" --list-known-versions
```

内置构建和过去手动登记的构建共同参与去重。首次遇到某个版别（如 ENT）会建立该版别的基线。同一版别内依次比较四段数字版本号、构建日期、构建流水号和 Pack 数字。省略 Pack 和显式 Pack0 分别记录。输入可带首尾空白，大小写及数字前导零不影响身份。高于该版别已知最高构建时显示新旧两个版本，低于最高的首次登记作为旧版补录，再次登记同一构建显示「重复」。

`--list-known-versions` 按版别和版本升序列出所有已知构建。手动记录保存在 dm-cli 数据目录下的 `@guangl/dm-database-upgrade-remind/manual-versions.txt`。`--list-versions` 只列随程序提供的参数清单。

## 导入一个构建的默认参数

### 从实例直接采集

在能连接源库、已安装达梦 dmPython 驱动的机器上运行发行包中的脚本。下面使用本机 5236 端口和示例只读账号 `review_reader`，请换为实际连接信息。

```sh
python3 scripts/collect_defaults.py --host localhost --port 5236 --user review_reader -o defaults.dmbundle
dm-database-upgrade-remind import --bundle defaults.dmbundle
dm-database-upgrade-remind list --details
```

按提示输入密码。脚本查询实例版本、默认参数和采集统计，写成一个文件。可将该文件带到离线评审机执行导入。如果实例的版本信息不足以确认 Pack，请在数据库服务器上运行脚本，并用 `--dminit /path/to/dmdbms/bin/dminit` 指向**运行中实例实际使用的安装目录**。此时 Pack 取自该程序的 HELP 横幅，单凭基础版本相同无法核对两套安装的 Pack。导入时会核对参数总数、唯一名称数和 SQL NULL 数。采集包能分别保存 SQL NULL 与非 NULL 的空字符串，后者在报告中显示为「（空字符串）」。[达梦 dmPython 接口说明](https://eco.dameng.com/document/dm/zh-cn/pm/dmpython-interface.html)

### 手工导入已有 CSV

在对应构建的实例核对 `SELECT * FROM V$VERSION`，并将下列查询的全部结果导出为带表头的 UTF-8 CSV。保留字符串原值，SQL NULL 导出为空字段，报告将其显示为「待核实」。此 CSV 格式将空字符串也视为待核实。

```sql
SELECT PARA_NAME AS NAME, DEFAULT_VALUE
FROM V$DM_INI
ORDER BY PARA_NAME;
```

```sh
"$tool" --import-defaults "$build" defaults.csv
"$tool" --low-version "$low" --high-version "$build" --output review.md
```

`build` 填完整构建号，`low` 填另一个已有清单的构建号。导入后可在其他工作目录按构建号使用。可以先登记版本再导入，也可以直接导入。CSV 路径写成 `-` 可读标准输入。相同参数及默认值重复导入会返回成功；同一构建有冲突时保留先前的清单并报错。导入的 CSV 存放在插件数据目录的 `defaults/` 下，供本机 CLI 评审使用。随发行包提供的 DuckDB 快照保留内置数据。

### 核对采集统计

在导出 CSV 的同一源库执行以下查询，保留结果中的三个数字。第三列统计默认值为 SQL NULL 的行数。

```sql
SELECT COUNT(*) AS TOTAL_ROWS,
       COUNT(DISTINCT PARA_NAME) AS UNIQUE_NAMES,
       COUNT(*) - COUNT(DEFAULT_VALUE) AS NULL_DEFAULTS
FROM V$DM_INI;
```

例如，源库返回 830、830、42 时执行以下命令。

```sh
dm-database-upgrade-remind import "$build" defaults.csv --source-counts 830,830,42
dm-database-upgrade-remind list --details
```

导入回执显示 CSV 的实际行数、唯一参数名数和空值数。任一项与源库统计不符会中止导入。省略统计仍可导入，报告会提示「清单完整性未核实」。旧清单可以用相同内容加上统计再次导入完成核对。核验记录保存在清单同目录的同名 `.counts` 文件中。统计核对的范围是这三项数量，参数名和默认值的逐项复核仍需对照源库。

## 对照源实例

```sh
python3 scripts/collect_defaults.py --instance --host db --user reader -o prod.dmbundle
dm-database-upgrade-remind compare --from prod.dmbundle --to 8.1.4.116 -o prod-review.html
```

脚本通过同一连接读取源构建号及 `V$DM_INI` 的 `PARA_VALUE`、`FILE_VALUE`，核对参数总数和唯一名称数。缺少 Pack 信息时，按采集提示提供同一安装包的 `--dminit`。使用 `--from -` 可从标准输入读取实例包。版本默认值仍来自内置或已导入的清单。

以下命令用一条示例数据模拟实例已将 `CAST_DIGIT_MODE` 设为 `0`。这个值等于目标默认值，报告仍会在版本差异中列出 `1 → 0`，同一行还会显示实例导出的两个字段。实际评审时把 `--instance` 指向真实的导出文件。

```sh
printf '%s\n' 'PARA_NAME,PARA_VALUE,FILE_VALUE' 'CAST_DIGIT_MODE,0,0' > example-instance.csv
"$tool" --low-version "$low" --high-version "$high" \
  --instance example-instance.csv --output instance-review.md
```

上述示例在「默认值不同」中显示以下一行。

| 参数名 | 低版本默认值 | 高版本默认值 | 实例 CSV · PARA_VALUE | 实例 CSV · FILE_VALUE | 实例判断 |
| --- | --- | --- | --- | --- | --- |
| CAST_DIGIT_MODE | 1 | 0 | 0 | 0 | 运行值、文件值均与目标默认值一致 |

如果实例 CSV 缺少某个变化参数，同一行会显示「实例未导出此参数」。实例对照优先显示运行值与文件值不同、运行值偏离目标默认值及缺少资料的行。两个实例值均与目标默认值按原文一致时折叠展示。列缺失、单元格为空、目标默认值未知时均保留在关注项中。

CSV 须为 UTF-8，可带 BOM。表头要有一个参数名列（`PARA_NAME` 或 `NAME`）和至少一个其他字段，并至少有一行数据。表头和参数名去除首尾空白后，按 ASCII 大小写不敏感匹配。列名和参数名均须唯一。导出值保留原列名与顺序，含逗号、引号或换行的字段按 CSV 规则加引号。报告中的「（空字段）」表示实例导出单元格为空，「清单无此项」表示在对应版本清单中没有该参数名，「待核实」表示无法确认版本默认值。

源、目标均可使用完整构建号，或使用能唯一匹配已知构建的四段短版本号。目标版本须有内置或本地导入的默认参数清单。如果源实例版本未收录，把它的完整版本号传给 `--low-version` 并提供 CSV，工具将生成来源表和实例对照表，低版本默认值标为「待核实」。实例值不会补入版本默认值，报告也不据此判断是否显式配置或预测升级后的实际生效值。

## 升级后验收

```sh
dm-database-upgrade-remind compare --from before.dmbundle --to 8.1.4.116 --checklist plan.toml -o review.html
# 在同一实例升级后用 collect_defaults.py --instance 生成 after.dmbundle
dm-database-upgrade-remind verify --checklist plan.toml --from after.dmbundle -o acceptance.md
```

升级待办出现在终端摘要和报告首页。它按运行值与文件值不一致、运行值偏离目标默认值、资料不全的顺序呈现。已对齐的项保留在明细里。只提供版本号时，待办列出已确认的默认值变化，并给出实例采集命令。特定业务用例建议适用于内置 HWarm 8.1.4.80 Pack24 与 8.1.4.116 Pack6 之间的比较，其余构建使用通用复核步骤。

`--checklist` 创建 UTF-8 TOML 文件，已有文件会保留。以下为 DBA 在生成的 `[[checks]]` 条目中编辑的三个字段，其他字段保留原值。例中团队决定保留旧行为，并在业务回归后填写结果。

```toml
expected_run = "1"
business_result = "通过"
business_note = "订单金额过滤 SQL 在演练库返回的主键集合与基线一致"
```

- `expected_run` 填期望的 `PARA_VALUE`，按原文比较。留空表示待确认。已核实目标构建应无此参数时，可留空并添加 `expect_absent = true`，以完整采集包中无该名称作为验收条件。
- `business_result` 可填「未要求」「待验证」「通过」「失败」。DBA 执行业务用例，在 `business_note` 记录预期、实测结果或证据位置。参数匹配与业务结论分别展示。
- `verify` 先核对完整目标构建（含 Pack），再按清单列出符合预期、偏离预期、采集缺项及预期待确认。实例包包含构建号和参数；操作人需确认升级前后采集的是同一实例。验收范围为清单中的条目。
- 验收报告为 Markdown，默认输出到标准输出。`-o FILE` 原子保存，`--from -` 支持从标准输入读取升级后实例包。

## 对比两次实例采集

升级、重启或调整配置前后，各用 `collect_defaults.py --instance` 采集一次。先确认两次采集来自同一实例，再将两个包带到评审机运行以下命令。相同构建也可以对比，无需导入版本默认值或准备验收清单。

```sh
dm-database-upgrade-remind diff --before before.dmbundle --after after.dmbundle -o drift.md
```

报告按参数名对照两次的运行值（`PARA_VALUE`）和文件值（`FILE_VALUE`），也列出仅在一侧出现的参数。要确认参数是否改名或废弃，需核对相应构建的发行说明。v1 实例包把 SQL NULL 和空字符串都保存为空字段，报告只能按采集到的文本比较。

默认向标准输出写 Markdown，`-o FILE` 原子保存同一份报告。需要从标准输入读取时，把 `--before` 或 `--after` 的一个文件名换成 `-`。脚本可加 `--exit-code`，参数名集合、运行值或文件值有差异时，命令输出报告并返回 `3`。仅构建号不同、采集的参数相同时返回 `0`。省略该选项时，只要成功生成报告就返回 `0`。

## Linux shell 脚本

```sh
dm-database-upgrade-remind import "$build" < defaults.csv
dm-database-upgrade-remind import -- "$build" -defaults.csv
dm-database-upgrade-remind compare -c prod.toml -i - -o - < instance.csv > review.md
dm-database-upgrade-remind compare "$low" "$build" --log-level info -o review.md 2> review.log
```

`import BUILD` 省略文件名时读取标准输入。`--` 结束选项解析，可传入以连字符开头的文件名。`compare` 的版本号可从 TOML 读取，命令行提供的位置参数优先。支持 `-c`、`-i`、`-o` 以及 `--config=FILE` 等长选项形式。Shell 的 `>` 会在程序启动前截断文件，需要保留上次成功的报告时使用 `-o FILE`。

## 管道输入和输出

下面的命令从 stdin 读取 CSV，将 Markdown 写入 stdout，再由 `grep` 选出包含参数名的行。日志和诊断写入 stderr 或指定的日志文件。

```sh
printf '%s\n' 'NAME,PARA_VALUE' 'CAST_DIGIT_MODE,0' |
  "$tool" --low-version "$low" --high-version "$high" --instance - --output - |
  grep -F CAST_DIGIT_MODE
```

在 Linux 和 macOS 上，如果命令行和配置均未指定实例文件，工具会自动读取接入 stdin 的管道。使用文件重定向时写成 `--instance - < instance.csv`。配置中也可以写 `instance = "-"` 或 `output = "-"`。命令行的 `--output -` 可覆盖配置中的报告文件。要读写名为 `-` 的普通文件，使用 `./-`。

## Bash 和 Zsh 补全

项目支持 Bash 和 Zsh。将可执行文件放入 `PATH`，然后把对应的一行加入 shell 配置即可。Bash 使用 `~/.bashrc`：

```bash
eval "$(dm-database-upgrade-remind --completions bash)"
```

Zsh 使用 `~/.zshrc`，在 `compinit` 初始化后加载：

```zsh
autoload -Uz compinit && compinit  # 已初始化补全时可省略
source <(dm-database-upgrade-remind --completions zsh)
```

也可把 `dm-database-upgrade-remind --completions zsh` 的输出保存为 `fpath` 下的 `_dm-database-upgrade-remind`，再运行 `compinit`。两种 shell 均可补全子命令、构建号、CSV 和配置文件路径。例如键入 `dm-database-upgrade-remind imp` 后按 Tab 可补全 `import`，再输入构建号前缀按 Tab 选择已知版本。

## 选项

| 命令行 | TOML 字段 | 用法和默认行为 |
| --- | --- | --- |
| `--low-version VERSION` | `low_version` | 手动指定源版本的短版本号或完整构建号。 |
| `--high-version VERSION`、`--to VERSION` | `high_version` | 评审必填。指定已收录目标版本的短版本号或完整构建号。 |
| `--checklist FILE` | `checklist` | 生成可编辑的验收清单，保留已有文件。 |
| `--from BUNDLE` | `from` | 从实例包读取源版本与实例值，支持 `-`。与同层的 `low_version`、`instance` 互斥。 |
| `--instance FILE` | `instance` | 可选。读取 `V$DM_INI` CSV 并附上实例对照表。`-` 表示标准输入。 |
| `--output FILE` | `output` | 可选。终端默认显示摘要，重定向、管道或指定 `-` 时输出完整 Markdown。指定文件时，整份报告写成后原子替换目标。 |
| `--log-file FILE` | `log_file` | 可选。将日志追加到文件，默认写到标准错误。 |
| `--log-level LEVEL` | `log_level` | 可选 `error`、`info`、`debug`。设置日志文件时默认为 `info`，其余情况下为 `error`。 |
| `--config FILE` | — | 使用指定 TOML 文件。省略时优先读取当前目录的 `dm-database-upgrade-remind.toml`，其次读取 dm-cli 配置目录中的配置文件。 |
| `--completions SHELL` | — | 独立运行，向标准输出写出 `bash` 或 `zsh` 补全脚本。 |
| `--list-versions` | — | 独立运行，向标准输出逐行写出内置的完整达梦版本号。 |
| `--install-data` | — | 独立运行，将随程序发布的 DuckDB 快照部署至 dm-cli 数据目录下的 `@guangl/dm-database-upgrade-remind/versions.duckdb`，输出最终路径。同内容可重复执行。 |
| `--dameng-plugin-info` | — | 独立运行，向标准输出写出插件协议 v1 的 TOML 元数据，包括 ID、名称、描述和插件版本。 |
| `-V`、`--version` | — | 显示程序版本。 |
| `-h`、`--help` | — | 显示命令帮助。 |

`info` 记录评审的版本、报告去向和耗时，`debug` 还记录默认清单和实例记录数量。日志时间使用 UTC。报告与日志须写入不同文件，且均不能与配置或实例 CSV 指向同一文件。先创建所需的父目录。使用 `--output` 时，版本、配置或 CSV 校验失败会保留原报告。

## 配置和退出码

TOML 顶层支持上表中的七个字段，取值均为字符串。命令行逐项覆盖文件中的值，命令行指定实例包会覆盖配置中的源版本和实例 CSV，指定源版本或 CSV 也会覆盖配置中的实例包。其他未提供的选项沿用文件设置。配置中的相对路径以配置文件所在目录为起点，命令行的相对路径以当前工作目录为起点。显式指定的配置必须存在。工具遇到未知字段、无法读取或无法解析的配置会报错。

```sh
"$tool" --config config.example.toml --output review.md \
  --log-file review.log --log-level debug
```

要将配置作为当前目录的默认值，可在该目录放置 `dm-database-upgrade-remind.toml`。用户级配置可放入 `~/.config/dm-cli/@guangl/dm-database-upgrade-remind/config.toml`，支持 `XDG_CONFIG_HOME` 及 `DAMENG_CLI_HOME`。示例中提供的两个版本号可直接运行。[完整配置示例](../config.example.toml)

系统 I/O 故障会显示项目码、原生错误号和处理建议，例如 `DMR-IO-002` 表示目标卷空间不足。运行错误会写入已打开的评审日志，或在 stderr 提示独立错误日志的路径。逐条报错的触发条件和处理方法见[报错与排障手册](troubleshooting.md)。

| 退出码 | 含义 |
| --- | --- |
| `0` | `compare` 成功，或其他命令正常完成。`diff` 默认在生成报告后返回 `0`。 |
| `3` | `verify` 已生成报告，仍有偏离、缺项、未确认预期或未通过的必需业务验证。运行 `diff --exit-code` 时表示检测到实例参数差异。 |
| `1` | 输入、配置或 I/O 失败，例如实例采集包无效、验收构建不符或文件路径冲突。 |
| `2` | 用法错误，例如缺少必填参数、使用未知选项或将 `diff` 的两份输入都指定为 `-`。 |
| `141` | Unix 上写 stdout 时下游已关闭管道（`128 + SIGPIPE` 的惯用状态码）。此时程序安静退出。 |

在 Bash 或 Zsh 中运行多段管道时，可先执行 `set -o pipefail`，使调用方也能看到上游失败。下游用 `head` 提前退出时，如果上游仍在写入，整条管道可能返回 `141`。

## 通过 dm 使用插件补全

在 `dm 0.2.2` 下，从发行包目录执行 `dm install ./dm-database-upgrade-remind` 即可安装，执行 `dm @guangl/dm-database-upgrade-remind --version` 核对版本。

以下动态补全命令要求管理器同时支持 `@作者名/插件名` 和 `completion-v1`。已验证 `dm 0.4.1` 拒绝此命名格式，使用该版本时可运行独立命令 `dm-database-upgrade-remind`。对于满足这两个条件的 `dm` 宿主，在包含 `dm-plugin.toml` 与可执行文件 `dm-database-upgrade-remind` 的发行包目录执行 `dm install .`。源码构建可用以下命令准备同样的本地安装目录：

```sh
cargo build --release --locked --bin dm-database-upgrade-remind
mkdir -p target/dm-plugin
cp dm-plugin.toml target/release/dm-database-upgrade-remind target/dm-plugin/
dm install target/dm-plugin
```

已加载宿主补全的终端安装后即可使用。Bash 加载 `eval "$(dm completions bash)"`，Zsh 在 `compinit` 之后执行 `source <(dm completions zsh)`。输入 `dm @guangl/dm-database-upgrade-r` 后按 Tab 选择插件，继续按 Tab 可补全插件的子命令、构建号、文件路径和选项值。可用 `dm complete -- @guangl/dm-database-upgrade-remind compare --log-level de` 检查候选，应输出 `debug`。

## 通过 dm-cli 管理插件

`dm-cli` 是独立的插件管理器。以下命令需已安装支持命名空间的管理器，可先用 `dm-cli install --help` 确认支持的来源。两种来源都登记同一个插件 ID `@guangl/dm-database-upgrade-remind`。

**本地可执行文件。** 从项目根目录构建并安装到管理器。日常评审可以直接使用构建出的程序。

```sh
cargo build --release --locked
dm-cli install ./target/release/dm-database-upgrade-remind
dm-cli show @guangl/dm-database-upgrade-remind
./target/release/dm-database-upgrade-remind --config config.example.toml --output review.md
```

**GitHub 源码。** 管理器接受 GitHub 仓库简称或 HTTPS 地址，通过 Cargo 在本机编译。以下命令选择本项目的 Cargo 包和二进制目标。

```sh
repo='guangl/dm-database-upgrade-remind'
dm-cli install --github "$repo" --package dm-database-upgrade-remind --bin dm-database-upgrade-remind
dm-cli show @guangl/dm-database-upgrade-remind
```

要固定构建，在安装时加 `--rev`，将 `COMMIT_SHA` 替换为所需的完整提交号。以下命令将已登记的同 ID 插件替换为指定提交。

```sh
revision='COMMIT_SHA'
dm-cli install --github "$repo" --rev "$revision" \
  --package dm-database-upgrade-remind --bin dm-database-upgrade-remind --replace
```

管理器将程序复制到自己的插件目录。`dm-cli show @guangl/dm-database-upgrade-remind` 显示元数据及来源，`--path` 返回当前托管副本的路径。升级后重新查询即可找到新程序。

```sh
plugin=$(dm-cli show @guangl/dm-database-upgrade-remind --path)
"$plugin" --list-versions
"$plugin" --install-data
```

**更新与卸载。** 在同一个管理器目录中运行以下命令。若使用自定义管理目录，每次调用都要带相同的 `dm-cli --home DIR` 或设置 `DAMENG_CLI_HOME`。

```sh
dm-cli list
dm-cli update
dm-cli upgrade --dry-run @guangl/dm-database-upgrade-remind
dm-cli upgrade @guangl/dm-database-upgrade-remind
```

`update` 刷新来源索引，`upgrade` 替换有更新的程序。本地来源需把同 ID、版本号更高的可执行文件放回原安装路径。GitHub 默认分支按远端提交变化更新。固定提交会跳过常规升级，要更换提交，使用新的 `--rev` 重新执行上面的 `install --replace`。

卸载管理器登记的插件可运行 `dm-cli remove @guangl/dm-database-upgrade-remind`。

新安装的独立命令使用管理器数据目录下的 `@guangl/dm-database-upgrade-remind/`。已有的独立安装在新目录缺失时继续使用旧的 `@guangl/upgrade-remind/` 或 `dm-upgrade-remind/` 数据，旧版全局配置也可继续读取。由宿主启动时，以宿主提供的插件专属数据目录为准。

### 迁移旧插件

历史宿主记录可能使用 `@guangl/upgrade-remind`、`upgrade-remind`、`dm-upgrade-remind` 或 `dm_upgrade_remind`。升级宿主后，先将需保留的旧宿主插件数据备份，再按新 ID 安装；宿主分配的新数据目录须显式迁入原清单。管理器按 ID 跟踪升级，改名需手动迁移。先安装新 ID，确认能够评审后，再移除旧记录。

```sh
dm-cli install --github guangl/dm-database-upgrade-remind --package dm-database-upgrade-remind --bin dm-database-upgrade-remind
dm-cli show @guangl/dm-database-upgrade-remind
```

本地构建也可以用本节的本地安装命令。将已有脚本中的可执行文件名更新为 `dm-database-upgrade-remind`，运行一次评审验证结果。确认完成后执行 `dm-cli remove dm_upgrade_remind` 移除旧插件记录。Cargo 单独安装的旧包可用原安装目录对应的 `cargo uninstall dm_upgrade_remind` 或 `cargo uninstall --root DIR dm_upgrade_remind` 卸载。
