# dm-upgrade-remind 命令参考

`dm-upgrade-remind` 在本地生成达梦数据库升级参数评审报告。版本默认参数随程序发布。按版本比对时只需两个完整版本号，要核对源实例的现状时再提供一份 CSV。

## 从两个版本开始

以下命令从项目根目录运行。在同一终端内执行各示例以复用变量。版本号含有空格和括号，传参时要保留引号。

```sh
cargo build --release --locked
tool=./target/release/dm-upgrade-remind
"$tool" --list-versions

low='V8.1.4.80-Build(2025.07.28-285229)ENT Pack24'
high='V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'
"$tool" --low-version "$low" --high-version "$high" --output review.md
```

从 `--list-versions` 的输出中任选两个不同构建，按实际升级方向指定低、高版本。报告会列出两个版本及来源、仅单侧有的参数、默认值不同的参数，以及双方都有但默认值待核实的参数。例如，上述版本的 `CAST_DIGIT_MODE` 默认值从 `1` 变为 `0`。单侧缺项仅表明该构建的清单没有这个名称，废弃或改名需另查发行说明。[内置清单采集记录](../catalogs/README.md)

要在 SQL 中筛选参数或汇总差异，可直接查询已发布的 DuckDB 快照。版本默认值和本命令使用同一批来源数据。[列出版本与 SQL 对照](../catalogs/README.md#用-duckdb-查询版本和参数)

## 对照源实例

以下命令用一条示例数据模拟实例已将 `CAST_DIGIT_MODE` 设为 `0`。这个值等于目标默认值，报告仍会在版本差异中列出 `1 → 0`，并在实例表中保留两个导出字段。实际评审时把 `--instance` 指向真实的导出文件。

```sh
printf '%s\n' 'PARA_NAME,PARA_VALUE,FILE_VALUE' 'CAST_DIGIT_MODE,0,0' > example-instance.csv
"$tool" --low-version "$low" --high-version "$high" \
  --instance example-instance.csv --output instance-review.md
```

CSV 须为 UTF-8，可带 BOM。表头要有一个参数名列（`PARA_NAME` 或 `NAME`）和至少一个其他字段，并至少有一行数据。表头和参数名去除首尾空白后，按 ASCII 大小写不敏感匹配。列名和参数名均须唯一。导出值保留原列名与顺序，含逗号、引号或换行的字段按 CSV 规则加引号。报告中的「（空字段）」表示实例导出单元格为空，「清单无此项」表示在对应版本清单中没有该参数名，「待核实」表示无法确认版本默认值。

目标版本须已收录。如果源实例版本未收录，把它的完整版本号传给 `--low-version` 并提供 CSV，工具将生成来源表和实例对照表，低版本默认值标为「待核实」。实例值不会补入版本默认值，报告也不据此判断是否显式配置或预测升级后的实际生效值。

## 选项

| 命令行 | TOML 字段 | 用法和默认行为 |
| --- | --- | --- |
| `--low-version VERSION` | `low_version` | 评审必填。指定低版本或源实例的完整版本号。 |
| `--high-version VERSION` | `high_version` | 评审必填。指定已收录的目标高版本完整版本号。 |
| `--instance FILE` | `instance` | 可选。读取 `V$DM_INI` CSV 并将实例对照表附在报告中。 |
| `--output FILE` | `output` | 可选。默认将 Markdown 报告写到标准输出。指定文件时，整份报告写成后原子替换目标。 |
| `--log-file FILE` | `log_file` | 可选。将日志追加到文件，默认写到标准错误。 |
| `--log-level LEVEL` | `log_level` | 可选 `error`、`info`、`debug`。设置日志文件时默认为 `info`，其余情况下为 `error`。 |
| `--config FILE` | — | 使用指定 TOML 文件。省略时尝试读取当前目录中的 `dm-upgrade-remind.toml`。 |
| `--list-versions` | — | 独立运行，向标准输出逐行写出内置的完整达梦版本号。 |
| `--dameng-plugin-info` | — | 独立运行，向标准输出写出插件协议 v1 的 TOML 元数据，包括 ID、名称、描述和插件版本。 |
| `-V`、`--version` | — | 显示程序版本。 |
| `-h`、`--help` | — | 显示命令帮助。 |

`info` 记录评审的版本、报告去向和耗时，`debug` 还记录默认清单和实例记录数量。日志时间使用 UTC。报告与日志须写入不同文件，且均不能与配置或实例 CSV 指向同一文件。先创建所需的父目录。使用 `--output` 时，版本、配置或 CSV 校验失败会保留原报告。

## 配置和退出码

TOML 顶层支持上表中的六个字段，取值均为字符串。命令行逐项覆盖文件中的值，未提供的选项沿用文件设置。配置中的相对路径以配置文件所在目录为起点，命令行的相对路径以当前工作目录为起点。显式指定的配置必须存在。工具遇到未知字段、无法读取或无法解析的配置会报错。

```sh
"$tool" --config config.example.toml --output review.md \
  --log-file review.log --log-level debug
```

要将配置作为当前目录的默认值，可在该目录放置 `dm-upgrade-remind.toml`。示例中提供的两个版本号可直接运行。[完整配置示例](../config.example.toml)

| 退出码 | 含义 |
| --- | --- |
| `0` | 成功写出报告，或成功显示帮助、版本、内置版本列表、插件元数据。报告中发现差异也返回 `0`。 |
| `1` | 评审或 I/O 失败，例如缺少版本、构建未收录、配置或 CSV 无效、文件路径冲突。原因写到标准错误。 |
| `2` | 命令行语法错误，例如未知选项、缺少选项值或传入无效的日志级别。 |

## 通过 dm-cli 管理插件

`dm-cli` 是独立的插件管理器。以下命令需已安装该管理器，可先用 `dm-cli install --help` 确认支持的来源。两种来源都登记同一个插件 ID `dm-upgrade-remind`。

**本地可执行文件。** 从项目根目录构建并安装到管理器。日常评审可以直接使用构建出的程序。

```sh
cargo build --release --locked
dm-cli install ./target/release/dm-upgrade-remind
dm-cli show dm-upgrade-remind
./target/release/dm-upgrade-remind --config config.example.toml --output review.md
```

**GitHub 源码。** 管理器接受 GitHub 仓库简称或 HTTPS 地址，通过 Cargo 在本机编译。以下命令选择本项目的 Cargo 包和二进制目标。

```sh
repo='guangl/dm-upgrade-remind'
dm-cli install --github "$repo" --package dm-upgrade-remind --bin dm-upgrade-remind
dm-cli show dm-upgrade-remind
```

要固定构建，在安装时加 `--rev`，将 `COMMIT_SHA` 替换为所需的完整提交号。以下命令将已登记的同 ID 插件替换为指定提交。

```sh
revision='COMMIT_SHA'
dm-cli install --github "$repo" --rev "$revision" \
  --package dm-upgrade-remind --bin dm-upgrade-remind --replace
```

管理器将程序复制到自己的插件目录，`dm-cli show` 显示元数据及来源。当前管理器没有 `run` 子命令，安装也不会在 PATH 中创建 `dm-upgrade-remind`。需要直接调用 GitHub 构建时，可从同一仓库和提交用 Cargo 安装到指定目录，再用明确的路径运行。

```sh
install_dir="$PWD/review-tools"
cargo install --locked --git "https://github.com/$repo.git" --rev "$revision" \
  --root "$install_dir" --bin dm-upgrade-remind dm-upgrade-remind
"$install_dir/bin/dm-upgrade-remind" --list-versions
```

**更新与卸载。** 在同一个管理器目录中运行以下命令。若使用自定义管理目录，每次调用都要带相同的 `dm-cli --home DIR` 或设置 `DAMENG_CLI_HOME`。

```sh
dm-cli list
dm-cli update
dm-cli upgrade --dry-run dm-upgrade-remind
dm-cli upgrade dm-upgrade-remind
```

`update` 刷新来源索引，`upgrade` 替换有更新的程序。本地来源需把同 ID、版本号更高的可执行文件放回原安装路径。GitHub 默认分支按远端提交变化更新。固定提交会跳过常规升级，要更换提交，使用新的 `--rev` 重新执行上面的 `install --replace`。

卸载管理器登记的插件可运行 `dm-cli remove dm-upgrade-remind`。若用 Cargo 另装了可直接调用的副本，该副本独立管理，可用 `cargo uninstall --root "$install_dir" dm-upgrade-remind` 卸载。

### 迁移旧插件

旧版本的包名、可执行文件名和插件 ID 为 `dm_upgrade_remind`。管理器按 ID 跟踪升级，改名需手动迁移。先安装新 ID，确认能够评审后，再移除旧记录。

```sh
dm-cli install --github guangl/dm-upgrade-remind --package dm-upgrade-remind --bin dm-upgrade-remind
dm-cli show dm-upgrade-remind
```

本地构建也可以用本节的本地安装命令。将已有脚本中的可执行文件名更新为 `dm-upgrade-remind`，运行一次评审验证结果。确认完成后执行 `dm-cli remove dm_upgrade_remind` 移除旧插件记录。Cargo 单独安装的旧包可用原安装目录对应的 `cargo uninstall dm_upgrade_remind` 或 `cargo uninstall --root DIR dm_upgrade_remind` 卸载。
