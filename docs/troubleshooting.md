# dm-database-upgrade-remind 报错与排障手册

适用于本仓库的独立命令 `dm-database-upgrade-remind`、随包采集脚本及本项目的维护工具。先查退出码，再在本页搜索终端消息中固定的几个字。路径、构建号、行号和操作系统附加的原因会随现场变化。

## 查看项目错误码和日志

终端消息由失败操作、路径、项目错误码、中文说明、处理建议和系统原文组成。脚本可记录进程退出码判断任务状态，运维人员可搜索方括号里的项目码归类问题。例如保存报告时遇到磁盘写满，进程返回 1，终端和日志均包含 `[DMR-IO-002]` 及原生系统码。已发布的 v0.1.3 可用原始英文消息或系统码查询本手册。

| 日志场景 | 去哪里查 |
| --- | --- |
| 评审命令指定 `--log-file review.log` 或配置项 `log_file` | 日志正常打开后，错误以 UTC 时间和 `ERROR` 级别追加到该文件。若要在目标卷已满时仍能记录错误，可把日志放在另一可写卷。 |
| 没有指定日志、尚未完成路径校验、日志无法打开，或运行 `import`、`verify` 等独立命令遇到运行错误 | 查看 stderr 的「错误日志」路径。每次失败创建独立的 `error-*.log`，存放于 `$XDG_STATE_HOME/dm-database-upgrade-remind/logs/`，通常为 `~/.local/state/dm-database-upgrade-remind/logs/`。Rust CLI 找不到用户状态根目录时使用系统临时目录。 |
| 采集脚本运行失败、维护脚本遇到操作系统异常 | 查看 stderr 的「错误日志」路径。采集脚本和随包的 `scripts/io-errors.tsv` 放在同一目录即可使用完整分类；单独复制脚本时，系统故障按通用码 `DMR-IO-999` 报告。 |
| 指定日志写入失败 | stderr 同时显示原始错误和日志故障；CLI 尝试写独立错误日志。如果独立日志也无法写入，stderr 会提示「无法保存错误日志」。 |
| 帮助、命令行解析、验收待办和 Unix stdout 断管 | 帮助走标准输出；参数解析错误见 stderr；返回 3 的验收项或实例参数差异见报告；Unix stdout 提前关闭保留 141 的静默退出行为。 |

已分类的项目码见下文系统对照表。其余有原生编号的系统错误以 `DMR-IO-999` 保留原文。CSV 格式校验、参数校验及只含数据库厂商信息的驱动异常保留各自消息。磁盘或网络故障只有在操作系统、驱动或库向应用返回错误时才能记录，进程被强制终止或整机掉电可能没有应用日志。

## 先查退出码

| Return code | Description | 下一步 |
| --- | --- | --- |
| 0 | 命令成功，包括显示帮助、常规比较发现差异、重复登记相同构建。 | 比较成功后仍须查看报告里的升级待办。 |
| 1 | CLI 已开始处理，但配置、构建、输入数据、文件或运行环境有问题。Python 工具的采集或校验失败也通常返回 1。 | 按 stderr 的原文定位下表。带路径的错误优先核对该路径和末尾原因。 |
| 2 | 用法错误，包括参数解析失败、必需参数缺失、选项冲突、短版本号有歧义。 | 运行相应子命令的 `--help`，修正调用。 |
| 3 | `verify` 有待处理的验收项，或 `diff --exit-code` 检测到参数集合、运行值或文件值有差异。 | 报告已生成。验收时核对期望值和业务结果，对比两个实例包时核对变更记录。此时 stderr 可以为空。 |
| 141 | Unix 下 CLI 写标准输出时下游管道已关闭。 | 使用 `head` 等提前结束读取时可能符合预期。需要完整报告时直接用 `-o review.md` 保存。 |

在 Bash / Zsh 中可单独运行命令并立即记录其状态。例如，已有清单与升级后实例包时，在可写目录执行以下命令。标准输出、错误和验收结果各有去向，避免管道末端的退出码掩盖插件状态。

```sh
rc=0
dm-database-upgrade-remind verify --checklist plan.toml --from after.dmbundle -o acceptance.md 2>verify.err || rc=$?
printf 'return code = %s\n' "$rc"
```

PowerShell 中在调用可执行文件后立即读取 `$LASTEXITCODE`。本手册的 CLI 返回码取自插件进程，采集消息里可能另含 dmPython 或数据库返回的错误号，诊断连接问题时应一并保留。

## 命令、构建号与配置

| 报错原文或关键词 | 码 | 原因与解决方法 |
| --- | --- | --- |
| `unexpected argument`、`unrecognized subcommand`、`required arguments`、`cannot be used with`、`invalid value` | 2 | 对照当前子命令的帮助检查拼写、必填值和互斥项。例如用 `compare --from before.dmbundle --to 8.1.4.116` 时移除源版本和 `--instance`。完整构建号含空格和括号，请整体加引号。 |
| `请指定源版本`、`缺少 --low-version、配置项 low_version 或 --from` | 2 | 快速版本对照可用 `dm-database-upgrade-remind compare 8.1.4.80 8.1.4.116`。实例预检则用上行的 `--from` 和 `--to`。 |
| `需要完整达梦构建号`、`源构建号 … 无效`、`目标构建号 … 无效` | 2（参数），1（文件内容） | `add`、按构建导入 CSV 需要完整号，例如 `'V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'`。比较时还接受四段短号。若报错来自采集包或清单，核对包内构建信息并从对应实例重新采集，或恢复正确清单。 |
| `未匹配到已知构建` | 1 | 短号没有匹配项。用 `dm-database-upgrade-remind list --details` 核对，再指定完整号；需要该版本默认值时还须导入清单。 |
| `匹配到多个构建，请指定完整构建号` | 2 | 同一四段号对应多个构建，从错误列出的候选中选择与实例的日期、修订号、版别、Pack 一致的一行。 |
| `低版本和高版本的版本号相同` | 1 | 两个输入解析为同一构建，核对源实例和实际升级目标。 |
| `未收录版本` | 1 | 缺少默认参数快照。用对应构建采集默认包，再运行 `dm-database-upgrade-remind import --bundle defaults.dmbundle`。目标快照始终必需；有源实例数据时可在缺源快照的情况下预检。`add` 只登记构建号。 |
| `版本记录无效` | 1 | 检查插件数据目录的 `manual-versions.txt` 及 `defaults/` 中的 CSV 文件名。备份后按报出的记录纠正，手动登记文件应每行一个完整构建号，再运行 `list --details`。 |
| `读取配置 … 失败`、`配置 … 无效，请检查 TOML 语法、字段名和字段类型` | 1 | 核对实际加载的路径及提示行，与发行包的 `config.example.toml` 比较。使用下划线字段名，路径和版本写成字符串，日志级别为 `error`、`info` 或 `debug`。可用 `compare --config 文件` 指定配置。 |
| `须为非空版本号`、`须为非空路径`、`配置中的 from 与 low_version、instance 不能同时使用` | 1 | 删除不用的键或填入有效值。源数据选 `from`，或选 `low_version` 并按需提供 `instance`。配置内的相对路径以配置文件所在目录为基准，命令行路径以工作目录为基准。 |

## 采集实例与默认值

以下消息来自 `python3 scripts/collect_defaults.py`。参数解析失败返回 2，表内采集错误返回 1。默认模式生成供 `import --bundle` 使用的默认参数包；加 `--instance` 生成供 `compare --from`、`verify --from` 或 `diff` 使用的实例包。

| 报错原文或关键词 | 原因与解决方法 |
| --- | --- |
| `请先安装可用的达梦 dmPython 驱动` | 在运行脚本的同一个 Python 环境中安装与客户端架构相符的驱动和所需客户端库，先用 `python3 -c "import dmPython"` 验证。 |
| `采集失败：…`（驱动、连接、权限或文件异常） | 保留后面的驱动错误号和描述。连接失败核对 `--host`、`--port`、服务状态及账号；查询失败用同一账号检查能否查询 `V$INSTANCE` 和 `V$DM_INI`。密码输入遇到 EOF 时在交互终端重试。文件异常检查 `-o` 的父目录是否存在且可写。 |
| `V$INSTANCE 必须返回一条实例记录`、`无法识别 V$INSTANCE 构建字段`、`V$INSTANCE 的 BUILD_VERSION 与 ID_CODE 不一致` | 用同一连接执行 `SELECT SVR_VERSION, BUILD_VERSION, ID_CODE FROM V$INSTANCE`。核对目标节点、行数和原始字段。若字段格式尚未支持，将这三个构建字段交给维护者核对。 |
| `ID_CODE 未提供 Pack`、`dminit HELP 的完整构建号与源实例不一致或横幅格式无法识别` | 指定该实例同一安装包的 `--dminit /实际安装目录/bin/dminit`。脚本只调用 HELP；若提示无法执行、超时或退出异常，单独运行该程序的 `HELP` 核对权限、横幅和构建号。 |
| `参数记录与源库统计不符或存在重复名称` | 重新查询 `V$DM_INI` 的行数、不同参数名数，默认值采集还要核对 SQL NULL 数。在同一实例、参数记录稳定时重新采集。 |
| `无效的参数名`、`的值并非字符串或 SQL NULL` | 采集器要求参数名仅含大写 ASCII 字母、数字、下划线。检查报出的记录和驱动返回类型，保留原始值供维护者核对。 |

## 读取 CSV、采集包与导入

本节默认返回 **1**。看到 `读取标准输入失败`、`读取 … 失败` 或文件路径前缀时，继续查冒号后的原因。

| 报错原文或关键词 | 原因与解决方法 |
| --- | --- |
| `无法打开`、`读取采集文件失败` | 核对输入路径、读权限和 UTF-8 编码。标准输入方式要确认上游成功写出完整内容。Unix 下未显式指定实例输入时，管道或套接字也可能被当作实例 CSV 读取。 |
| `采集文件标识或格式版本不正确，需要` | 核对首行：默认包为 `DM-UPGRADE-DEFAULTS 1`，实例包为 `DM-UPGRADE-INSTANCE 1`。普通默认值 CSV 用 `import '完整构建号' defaults.csv`，普通实例 CSV 用 `compare 源版本 目标版本 --instance instance.csv`。 |
| `实例包记录数无效`、`实例包记录数不符`、`实例包需要 PARA_VALUE、FILE_VALUE 两列` | 重新采集或传输完整的 `--instance` 包。第三行是十进制记录数，其后 CSV 标准表头为 `NAME,PARA_VALUE,FILE_VALUE`。 |
| `CSV 第 … 列缺少列名`、`CSV 列名重复`、`CSV 参数名列有歧义` | 修正表头的空字段、尾随逗号和重复列名。名称列只保留 `PARA_NAME` 或 `NAME` 之一；大小写和两端空格不区分。 |
| `CSV 缺少参数名列`、`CSV 仅包含参数名，缺少参数值列` | 用含名称列和相应值列的 CSV 重新导出，确认分隔符为逗号。实例对照宜导出 `PARA_NAME,PARA_VALUE,FILE_VALUE`。 |
| `CSV 第 … 条数据记录的参数名为空`、`CSV 参数名重复`、`CSV 没有参数记录` | 按记录号或参数名查原始导出。去掉空名称，核对大小写归一后重名的行；只有表头时重新导出明细。 |
| `CSV 引号字段未闭合`、`CSV 字节偏移 … 处的引号格式有误`、`CSV error`、`UTF-8` | 核对文件是否截断、各记录字段数是否与表头一致、编码是否为 UTF-8。建议用 CSV 写入器重新导出，包含逗号、换行或引号的字段整体加双引号，字段内双引号写两次。 |
| `默认参数 CSV 需要 NAME（或 PARA_NAME）和 DEFAULT_VALUE 两列`、`采集文件需要 NAME、DEFAULT_VALUE、IS_NULL 三列` | 普通默认值 CSV 可用 `NAME,DEFAULT_VALUE`。需区分空字符串和 SQL NULL 时使用 `NAME,DEFAULT_VALUE,IS_NULL`；默认包必须带标志列，值列顺序如上。 |
| `无效的参数名`、`IS_NULL 必须为 0 或 1，且为 1 时默认值必须为空` | 核对名称只含字母、数字、下划线。SQL NULL 写空值并标 1，真实空字符串写空值并标 0。两列 CSV 会把空值读作 NULL。 |
| `统计格式为 总数,唯一参数名数,NULL数` | 传给 `--source-counts` 时格式错返回 **2**；包内或已存 `.counts` 格式错返回 **1**。按顺序提供三个非负整数，以英文逗号分隔。 |
| `采集统计不匹配` | 源统计与解析出的记录不同。核对同一实例的 `COUNT(*)`、`COUNT(DISTINCT PARA_NAME)`、`COUNT(*) - COUNT(DEFAULT_VALUE)` 和导出范围，重新导入同一批次的数据。若提示本地 `.counts` 路径，从可信备份核对同名 CSV 与统计文件。 |
| `已有不同的默认参数清单，已保留原记录` | 同一完整构建号已有不同内容。比对构建号、来源实例、参数名、空字符串及 NULL；保留两份证据，确认正确来源后再处理。相同清单可重复导入。 |

`清单完整性未核实` 是报告状态。使用源库采集包或携带真实源库统计的 `import --source-counts` 导入后，可用 `list --details` 查看是否已核对。

## 磁盘、文件系统与网络故障速查

**先看失败操作，再查系统码。** 例如下面两条是 macOS 上运行 CLI 的 stderr，进程退出码均为 **1**。第一条发生在打开输入时，第二条发生在保存报告时。示例中的卷路径和随机临时文件名已简化。

```text
无法打开 missing.csv：[DMR-IO-006] 文件或路径不存在。检查文件名、父目录、挂载点和链接目标后重试。 原因：No such file or directory (os error 2)
写入 /volume/review.md 输出失败：[DMR-IO-002] 目标卷空间不足。检查目标目录所在卷的容量和可用文件数，释放空间或改用其他可写卷后重试。 原因：No space left on device (os error 28) at path "/volume/.tmp…"
```

`(os error N)` 是操作系统编号。Python 采集脚本可能显示 `采集失败：[Errno N] …`，Windows 上也可能显示 `[WinError N]`。先记录操作系统和完整消息，再按对应列查号。例如 Windows 的系统码 5 表示拒绝访问，Linux 和 macOS 的 errno 5 表示 I/O 错误。项目自行校验产生的「需要普通文件」「路径冲突」「采集统计不匹配」只有 CLI 退出码，消息不含系统编号。

### Linux 和 macOS

表中数字分别为 Linux（发行包的 x86-64、AArch64）和 macOS 的 errno。消息列给出可搜索的英文关键词，具体措辞随系统语言和运行库变化。除单列说明的管道情况，下表所述 I/O 错误传到 CLI 顶层时返回 **1**。

| 项目错误码 | 故障与消息关键词 | 系统错误 | Linux | macOS | 如何处理并确认 |
| --- | --- | --- | ---: | ---: | --- |
| `DMR-IO-001` | 磁盘读写或同步失败 · `Input/output error` | EIO | 5 | 5 | 读失败时记录源文件和卷，从可信备份或源库重新取得副本并核对摘要或统计。写入或同步失败时改在健康卷生成新文件，交存储管理员核查对应时间的设备、阵列或网络卷日志。持续出现时先保护可读数据。 |
| `DMR-IO-002` | 目标卷已满 · `No space left on device` | ENOSPC | 28 | 28 | 对**报错路径的父目录**运行 `df -h .`（先切到该目录），Linux 再用 `df -i .` 查 inode。释放该卷空间或改用有余量的目录。原子写入期间新旧文件可能同时占空间，重跑后打开新报告。 |
| `DMR-IO-003` | 用户或共享目录配额用尽 · `quota exceeded` | EDQUOT | 122 | 69 | 即使卷还有空间，也要核对运行账号、组或 NAS 共享目录的配额。释放该配额下的空间或申请调整，用原账号重试。 |
| `DMR-IO-004` | 文件系统只读 · `Read-only file system` | EROFS | 30 | 30 | 只读介质、快照或只读挂载无法落盘。报告和日志改到可写卷；若原先可写的卷突然只读，请管理员核查卷健康状态后再恢复写入。 |
| `DMR-IO-005` | 无读写或目录通行权限 · `Permission denied` | EACCES | 13 | 13 | 用运行 CLI 的账号检查源文件读权限、各级目录通行权限和目标目录的创建、替换权限。在授权目录用新文件名重试。 |
| `DMR-IO-005` | 操作被策略拒绝 · `Operation not permitted` | EPERM | 1 | 1 | 检查文件不可变标志、系统保护及应用的文件访问授权；macOS 还可检查发起命令的终端是否获准访问该文件夹。使用获准位置验证。 |
| `DMR-IO-006` | 源文件、父目录或链接目标不存在 · `No such file or directory` | ENOENT | 2 | 2 | 核对实际工作目录、文件名和链接目标。确认挂载点已挂载后，再为报告、日志或采集包建立所需父目录。 |
| `DMR-IO-007` | 中间路径是普通文件 · `Not a directory` | ENOTDIR | 20 | 20 | 如 `data.csv/child` 会失败。逐级检查，改用真实目录作为父路径。 |
| `DMR-IO-007` | 把目录当作文件 · `Is a directory` | EISDIR | 21 | 21 | 指定具体 CSV、配置或输出文件名。若项目在预检时发现，会先显示「需要普通文件」。 |
| `DMR-IO-008` | 目标已存在 · `File exists` | EEXIST | 17 | 17 | 可能有另一个进程先创建了验收清单。检查已有内容，保留已填写清单，用新名称生成。导入相同快照会单独按内容判重。 |
| `DMR-IO-009` | 文件或路径名过长 · `File name too long` | ENAMETOOLONG | 36 | 63 | 缩短目录层级和文件名，尤其是过长的单级名称，再用缩短后的路径重跑。 |
| `DMR-IO-009` | 链接循环 · `Too many levels of symbolic links` | ELOOP | 40 | 62 | 检查输入文件和父目录的链接指向，改用真实路径。 |
| `DMR-IO-010` | 文件过大 · `File too large` | EFBIG | 27 | 27 | 检查目标文件系统的单文件上限和启动进程的 `ulimit -f`。换到支持所需大小的卷或按管理策略调整限制。若进程收到文件大小限制信号，shell 状态还会反映信号。 |
| `DMR-IO-011` | 打开文件过多 · `Too many open files` | EMFILE / ENFILE | 24 / 23 | 24 / 23 | EMFILE 查启动进程继承的描述符和 `ulimit -n`，ENFILE 查系统全局文件表。降低并发或释放闲置句柄后重试。 |
| `DMR-IO-012` | 登记构建时锁资源耗尽 · `No locks available` | ENOLCK | 37 | 77 | 核查共享盘锁服务与资源，确认数据目录支持文件锁，再执行 `add`。运行中的登记进程须保留其锁文件。 |
| `DMR-IO-013` | 共享盘文件句柄过期 · `Stale file handle`、`Stale NFS file handle` | ESTALE | 116 | 70 | 核对服务端导出或文件是否被替换，请管理员恢复挂载。在新进程中重新打开原始输入，再检查输出确实位于预期共享盘。 |
| `DMR-IO-014` | 下游提前关闭 · `Broken pipe` | EPIPE | 32 | 32 | CLI 写 stdout 时返回 **141**，通常无 stderr。需要完整结果时直接用 `-o review.md`；若期望下游完整消费，还须查下游自身为何退出。 |

系统编号依据 [Linux 基础 errno](https://github.com/torvalds/linux/blob/master/include/uapi/asm-generic/errno-base.h)、[Linux 扩展 errno](https://github.com/torvalds/linux/blob/master/include/uapi/asm-generic/errno.h) 和 [Apple XNU errno](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/errno.h)。

### Windows

表内为 Win32 十进制系统码。中文系统的提示可能已本地化，可按数字或英文标识查找。Rust CLI 把这些文件操作失败作为运行错误报告时，进程返回 **1**。

| 项目错误码 | 系统码 | 错误标识与含义 | 如何处理并确认 |
| --- | ---: | --- | --- |
| `DMR-IO-003` | 1295 | `ERROR_DISK_QUOTA_EXCEEDED`，磁盘配额不足 | 核查运行账号在卷或共享目录中的配额，释放或调整后重试。 |
| `DMR-IO-006` | 2 / 3 | `ERROR_FILE_NOT_FOUND` / `ERROR_PATH_NOT_FOUND`，文件或目录路径不存在 | 核对文件名、盘符、父目录或 UNC 路径。使用计划任务或服务账号时，确认该账号能看到相同共享目录。 |
| `DMR-IO-005` | 5 | `ERROR_ACCESS_DENIED`，访问被拒绝 | 核对当前账号的文件及目录 ACL。写报告需要在目标目录创建临时文件并替换目标。用同一账号改存新文件验证。 |
| `DMR-IO-004` | 19 | `ERROR_WRITE_PROTECT`，介质写保护 | 检查介质或卷策略，将输出移到可写卷后重试。 |
| `DMR-IO-001` | 23 / 1117 | `ERROR_CRC` / `ERROR_IO_DEVICE`，数据校验或 I/O 设备错误 | 记录文件、盘符和时间，查系统事件日志的磁盘或存储事件。使用健康介质和可信输入副本重新生成并核对结果。 |
| `DMR-IO-001` | 29 / 30 | `ERROR_WRITE_FAULT` / `ERROR_READ_FAULT`，设备写入或读取失败 | 读失败核对输入介质、挂载状态及备份；写失败改存健康卷，并核查存储链路。 |
| `DMR-IO-012` | 32 / 33 | `ERROR_SHARING_VIOLATION` / `ERROR_LOCK_VIOLATION`，文件被占用或锁定 | 关闭占用报告、清单或数据库的查看器，协调其他写入进程正常退出后再试。也可先用新文件名验证能否写入。 |
| `DMR-IO-002` | 39 / 112 | `ERROR_HANDLE_DISK_FULL` / `ERROR_DISK_FULL`，目标卷可分配空间不足 | 核对报错路径所在卷的可用空间、共享盘配额及临时文件空间，再用相同账号重跑。 |
| `DMR-IO-013` | 53 / 64 | `ERROR_BAD_NETPATH` / `ERROR_NETNAME_DELETED`，共享路径不可达或连接中断 | 测试原 UNC 路径、服务端共享和账号访问。恢复连接后重新打开输入，并核对输出完整性。 |
| `DMR-IO-008` | 80 / 183 | `ERROR_FILE_EXISTS` / `ERROR_ALREADY_EXISTS`，目标已经存在 | 检查已有清单与并发操作，选择未使用的清单文件名后重试。 |
| `DMR-IO-009` | 206 | `ERROR_FILENAME_EXCED_RANGE`，名称或路径过长 | 缩短路径和单级文件名，从较短目录运行。 |
| `DMR-IO-014` | 109 | `ERROR_BROKEN_PIPE`，另一端已关闭管道 | 检查消费端为何退出，或直接保存报告到文件。Windows CLI 的 stdout 写失败走退出码 1。 |

Win32 系统编号见微软的[错误码 0–499](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-) 与[错误码 1000–1299](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--1000-1299-)。

### 采集连接失败时怎么查码

`collect_defaults.py` 捕获 dmPython 异常后打印 `采集失败：<驱动原文>`，返回 **1**。先记下驱动原文中的达梦错误号。如果驱动还提供下列系统原因，可继续定位。不同驱动版本、数据库状态和连接阶段可能产生不同的数据库错误号，单凭「连接失败」无法推定具体编号。

| 可能看到的原因 | Linux / macOS 系统码（若暴露） | 应检查什么 |
| --- | --- | --- |
| `Connection refused`（DMR-IO-015） | ECONNREFUSED，111 / 61 | 核对 `--host`、`--port` 与实际实例监听端口，在同一采集机验证能连接该实例后重试。 |
| `Connection timed out`、`Operation timed out`（DMR-IO-016） | ETIMEDOUT，110 / 60 | 检查到目标主机和端口的路由、防火墙与服务响应。若原文只指向 `dminit HELP` 子进程超时，改查本机 dminit 的执行环境。 |
| `Connection reset by peer`（DMR-IO-017） | ECONNRESET，104 / 54 | 对照数据库和网络设备日志检查期间是否断连、重启。连接稳定后重新采集完整包，并核对输出的记录数。 |
| 登录失败、账号无权查询视图 | 以 dmPython 实际给出的达梦错误号为准 | 用同一账号和实例验证登录，再分别查询 `V$INSTANCE` 和 `V$DM_INI`，据失败的操作修正凭据或查询授权。 |

### 写到一半失败，如何复查

| stderr 中的失败位置 | 磁盘上可能留下什么 | 恢复后的确认方式 |
| --- | --- | --- |
| `写入 … 输出失败` | CLI 的 `-o` 在同目录先写临时文件，刷新并同步成功后才替换报告。若替换前失败，已有报告仍是旧版。shell 的 `> report.md` 则可能提前截断文件。 | 在健康、可写的目录用新文件名重跑，核对本次退出码和报告中的构建号。 |
| `创建验收清单 … 失败`、`写入日志失败` | 报告先于验收清单生成。日志采用追加模式，日志里的最后一条也可能不完整。 | 分别确认报告、清单和日志。保留 DBA 填写过的清单，新生成的清单选未占用的名称。 |
| `写入 …defaults… 失败` | 导入先发布 CSV，再发布同名 `.counts`。中途失败可能已有 CSV，完整性仍显示未核实。 | 空间和权限恢复后重试导入同一份带统计的原包，用 `dm-database-upgrade-remind list --details` 确认显示「已核对采集统计」。 |
| `登记版本失败`、`安装 … 失败` | 登记历史和内置数据库都经临时文件发布。失败可能发生在创建、加锁、同步或最后发布阶段。 | 登记用 `list` 检查完整构建号；安装用 `--install-data` 重跑，相同内容的已有库可通过校验。 |
| `采集失败：[Errno …]` | 采集脚本先在目标目录写临时包，完成后替换目的文件。已有同名包可能仍来自上次采集。 | 修复后采集到新文件名，核对「已采集」回执、构建号与行数；默认包用 `import --bundle`，实例包用 `compare --from` 或 `verify --from` 校验。 |

**实测范围。** macOS 上用 CLI 复现了缺失文件、输入无读权限、中间路径非目录、目录误作输入、循环链接、文件名过长、目标目录无写权限，以及卷写满。磁盘写满测试使用独立的 20 MiB 卷，写报告返回 1 并显示系统码 28；指定日志和 stderr 都记录了 DMR-IO-002 及原始系统码，目标处的旧报告保持完整。释放空间后同一命令返回 0，生成 3,641 字节报告。介质损坏、网络中断和 Windows 故障条目依据代码传播路径与平台错误定义整理。

## 路径、日志、数据目录与补全

以下错误返回 **1**。系统附加的 `No such file or directory`、`Permission denied`、`No space left on device` 分别提示检查路径、权限、剩余空间。

| 报错原文或关键词 | 原因与解决方法 |
| --- | --- |
| `无法使用…路径`、`需要普通文件`、`缺少文件名`、`目标父路径不是目录`、`目标以目录分隔符结尾` | 给报告、日志、清单指定完整文件名。先创建父目录，核对路径中每一层都是目录，并检查被链接文件的类型。 |
| `与标准输入路径冲突`、`路径冲突` | 配置、实例输入、报告、日志、清单可能指向同一文件，包括硬链接或符号链接。为每个输出选独立文件，也检查 shell 的输入重定向。 |
| `无法检查标准输入`、`无法比较文件路径`、`无法检查 …` | 检查输入描述符及相关目录是否可访问，核对链接目标；从仍存在的目录以可读输入和独立输出重试。 |
| `写入 … 输出失败`、`输出失败`、`写入 … 失败`、`登记版本失败` | 核对消息里的目录、空间和写权限。报告或登记文件可能需要在同目录创建、同步、重命名临时文件；登记还需能锁定数据文件。标准输出异常可改用文件保存报告。 |
| `无法打开日志文件`、`写入日志失败` | 指定已存在且可写的日志父目录，检查剩余空间。若错误同时含原始评审原因和日志原因，两项均需处理。 |
| `DAMENG_CLI_HOME 不能为空`、`DM_PLUGIN_CONFIG_DIR 需要绝对路径`、`DM_PLUGIN_DATA_DIR 需要绝对路径`、`找不到数据目录` | 移除误设的空变量，或设置有效目录。宿主提供的插件目录必须为绝对路径；独立运行可设置 `DM_PLUGIN_DATA_DIR` 为专属数据目录的绝对路径。 |
| `无法启动 dm-cli`、`dm-cli config --path data 失败`、`dm-cli 数据目录不是 UTF-8`、`需要返回一行绝对路径` | 在相同环境运行 `dm-cli config --path data`。检查 PATH、可执行权限和宿主 stderr；成功输出应为 UTF-8 的单行绝对路径。也可显式指定已有插件数据所在的 `DM_PLUGIN_DATA_DIR`。 |
| `安装 … 失败`、`目标已存在且不是相同内容的数据库文件` | `--install-data` 仅接受相同内容的已有普通文件。保留现有库，检查路径是否为目录或链接；需要提取本版本内置库时，将 `DM_PLUGIN_DATA_DIR` 指向新的专属目录，再执行安装。 |
| 补全没有构建候选，或 `__complete` 返回系统错误 | 先运行 `dm-database-upgrade-remind list` 查出数据目录或版本记录错误，再从可访问的工作目录重试。无法加载候选时补全可能返回空列表且退出 0。 |

## 升级后验收

| 报错原文或报告状态 | 码 | 原因与解决方法 |
| --- | --- | --- |
| `--checklist 需要文件路径` | 2 | 为 `compare --checklist` 提供 TOML 文件路径，例如 `--checklist plan.toml`。 |
| `验收清单已存在`、`创建验收清单 … 失败` | 1 | 保留 DBA 已填写的清单。生成新版时使用未占用的文件名，检查父目录和写权限。报告先于清单写出，应分别检查两个文件。 |
| `读取清单 … 失败`、`验收清单格式错误`、`无法识别的验收清单格式版本` | 1 | 用 `verify --checklist` 指定可读的 UTF-8 TOML 文件。用当前版本的 `compare --checklist` 生成新模板，对照修正字段、类型及业务结果枚举，再迁入已确认的填写项。当前格式版本为 1。 |
| `目标构建不符` | 1 | 比较报错列出的清单目标与实际采集构建，确认升级是否完成、是否连到预期节点，再用升级后实例的 `--instance` 包验收。 |
| `清单参数名为空或重复`、`同时要求参数缺席和具体运行值` | 1 | 每个名称只保留一个条目。要求参数消失时设 `expect_absent = true` 并清空 `expected_run`；要求具体值时填写期望字符串并取消缺席要求。 |
| `偏离预期` | 3 | 实际运行值与期望字符串不同，或要求缺席的参数仍存在。DBA 核对升级方案和实际生效值，处置后重新采集并验收。 |
| `采集缺项`、`预期待确认` | 3 | 前者指参数或运行值缺失，需核对目标实例并补采；后者指已有运行值但清单未填写期望，需按已确认的升级方案填写 `expected_run`。 |
| 业务验证为 `待验证` 或 `失败` | 3 | 执行对应业务用例，处理失败原因，记录 `business_result` 和 `business_note`。参数全部符合、业务项全部为「通过」或「未要求」时，重跑 `verify` 返回 0。 |

## 直接用 DuckDB 比较版本

在 SQL 中调用 `compare_versions(lo, hi)` 时，下面三条消息由 SQL 宏抛出。SQL 调用方决定进程退出码；应用程序应捕获查询异常。先在当前打开的库中执行 `SELECT version FROM versions ORDER BY version`，把结果中的完整字符串作为参数。

| 查询错误 | 原因与解决方法 |
| --- | --- |
| `未知低版本`、`未知高版本` | 对应参数为 NULL 或没有精确匹配。核对版本字符串和打开的 DuckDB 文件。CLI 导入的本地 CSV 供 CLI 使用；要用 SQL 查询新快照，需由维护者将其加入参数库并重建。 |
| `低版本和高版本的版本号相同` | SQL 的两个版本参数相等。分别从版本表选取实际升级前后的完整构建号，再执行查询。 |

## 参数库、网页和发行维护

以下命令从源码仓库根目录运行。数据库校验可先执行 `python3 catalogs/manage.py check`。脚本的 `catalog check failed` 和 `catalog rebuild failed` 后接具体原因，退出码为 **1**；无效的脚本命令行参数返回 **2**。

| 报错原文或关键词 | 原因与解决方法 |
| --- | --- |
| `No module named 'duckdb'` | 在运行维护脚本的 Python 环境中安装项目指定版本：`python3 -m pip install duckdb==1.4.4`。 |
| `expected columns`、`expected … fields`、`empty catalog`、`invalid version metadata` | 对照已有 `catalogs/versions.csv` 的八列表头与顺序检查每条记录。补齐字段，清除首尾空白和控制字符。快照表头为 `NAME,DEFAULT_VALUE`。 |
| `duplicate version or snapshot`、`invalid snapshot filename`、`expected a regular file` | 构建号和快照名须唯一。将快照放在 catalogs 目录，用安全的 ASCII 文件名和小写 `.csv` 扩展名，避免与清单同名，并使用普通文件。 |
| `invalid package_sha256`、`invalid snapshot_sha256`、`SHA-256 mismatch` | 两个摘要字段应为 64 个十六进制字符。校验失败时从可信来源核实原包和快照，检查文件字节与换行是否改变，再修复来源文件或经确认的元数据。 |
| `invalid or duplicate parameter name`、`empty parameter snapshot` | 快照应有数据行，参数名唯一且仅含大写 ASCII 字母、数字和下划线。从对应构建核对并重新导出。 |
| `schema differs from schema.sql`、`differs from the source CSV records` | 确认 schema 和 CSV 是预期版本后，在维护副本依次执行 `python3 catalogs/manage.py rebuild` 与 `python3 catalogs/manage.py check`。 |
| `existing WAL must be checkpointed before replacement` | 先由库的管理者正常完成写入、执行 DuckDB 的 `CHECKPOINT` 并关闭连接，待数据库正常处理 WAL 后重建。手工删除 WAL 可能丢失已提交的数据。 |
| Cargo 构建脚本提示 `invalid headers`、`manifest headers`、`snapshot headers`、`invalid parameter name`、`duplicate parameter`、`empty manifest`、`duplicate version`、`duplicate snapshot`、`invalid snapshot filename`、`expected a regular snapshot file` 或 `invalid <字段>` | 按日志中的源文件、字段和上表的 CSV 规则修改后，先校验参数库，再执行 `cargo build --locked`。`write catalog registry` 表示无法写入构建输出，检查构建目录权限与空间。此处应读取 Cargo 的进程状态。 |
| `Regenerate docs/assets/catalog.js with scripts/build_web_catalog.py` | 网页数据与 CSV 不同步，`--check` 返回 1。执行 `python3 scripts/build_web_catalog.py` 后再加 `--check` 校验。若显示 Python 异常，按最后一行定位缺文件、表头、编码或写权限问题。 |
| HTML 报告出现 `missing parameter note reference` 或 `missing parameter description` | 程序内置的参数说明 TSV 缺列，可能使进程异常终止。使用者可先输出 Markdown 报告；维护者检查 `catalogs/parameter-notes.tsv` 的每行是否含制表符分隔的 name、reference、description 三列，修正后重新构建。 |
| 网页显示「请选择两个不同的已收录构建。」或「当前条件下没有匹配项」 | 网页提示无进程退出码。重新选择两个构建；结果为空时清除搜索词并切换差异分组。 |
| 发行任务提示 `Expected tag v…, got …` 或 `SHA-256 mismatch: <archive>` | 对应检查步骤返回 1。前者需核对标签与该提交的 Cargo 包版本；后者需从同一 Release 重新获取对应资产并对照 GitHub 的摘要，查明差异再继续发布。 |

仍无法解决时，请记录工具版本、子命令、退出码和完整 stderr。验收问题附上相关参数行及报告状态；采集问题附上驱动错误号、构建字段和脱敏后的表头或统计即可。评审命令如需更多上下文，可加 `--log-level debug --log-file review.log`。参数解析失败时查看 stderr；配置读取失败还可查看 stderr 指出的独立错误日志。
