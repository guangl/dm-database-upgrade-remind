# 内置达梦默认参数清单

以下两份清单来自 2026-12-01 在本地隔离虚拟机中运行的达梦企业版。每份清单覆盖对应构建的 `V$DM_INI` 全部记录，使用 `PARA_NAME` 和 `DEFAULT_VALUE` 两列。达梦文档将 `DEFAULT_VALUE` 定义为参数默认值。 [达梦系统管理员手册 · 动态性能视图](https://eco.dameng.com/document/dm/zh-cn/pm/dm8-admin-manual-appendix2.html)

| 清单 | 数据库完整构建 | V$VERSION 构建标识 | 记录数 | 默认值为 SQL NULL |
| --- | --- | --- | ---: | ---: |
| [8.1.4.80 Pack24](8.1.4.80-pack24.csv) | V8.1.4.80-Build(2025.07.28-285229)ENT Pack24 | 03134284368-20250728-285229-20149 | 830 | 42 |
| [8.1.4.116 Pack6](8.1.4.116-pack6.csv) | V8.1.4.116-Build(2025.09.09-292243)ENT Pack6 | 03134284404-20250909-292243-20164 | 846 | 42 |

## HTML 参数说明

[参数说明表](parameter-notes.tsv)收录这两个构建评审中出现的参数。标记为 `pack24`、`pack6` 和 `both` 的说明根据下表对应发行包中 `dmserver` 的同名配置项注释整理。[出处清单](note-sources.tsv) 以 `reference` 关联说明表，每行记录一个适用的完整 `version`、显示用的 `source` 和 `url`（HTTPS 链接，无链接填 `-`）。这两份 TSV 使用原始制表符分列，字段内不使用制表符或换行。`both` 只对应已复核的两行构建，不自动继承给后续版本；`*` 仅用于不限构建的通用手册来源。网页和 Rust 离线 HTML 报告按同一份清单匹配；同一参数在两个构建的取值含义有差异时，分别展示两条说明。比如 `CHAR_CHECK_INTEGRATED` 的 0 在 Pack24 注释中表示默认策略，Pack6 注释中表示跳过检查。

`storage` 和 `init` 条目整理自达梦手册。网页内嵌说明正文，并提供出处链接。默认值与差异计数始终取自版本清单。[DM 物理存储结构](https://eco.dameng.com/document/dm/zh-cn/pm/physical-storage.html) · [dminit 参数详解](https://eco.dameng.com/document/dm/zh-cn/pm/dminit-parameters.html)

## 构建与内容校验

| 文件 | SHA-256 |
| --- | --- |
| dm8_20250729_HWarm_kylin10_sp1_64_ent_8.1.4.80_pack24_bin-release.zip | `6892d4452eb31c4dfa4b465da95a073f9ba0bc5f35e43104a740effb3273e876` |
| dm8_20250910_HWarm_kylin10_sp1_64_ent_8.1.4.116_pack6_bin-release.zip | `3ac7ed5a8638d3c807afcf2d81599b3dca4f352ab9993678f897051819daebfd` |
| 8.1.4.80-pack24.csv | `048453f8a7818959c5a92d766839cde9f9df26e56511e6ee25c31bd87d609730` |
| 8.1.4.116-pack6.csv | `bc8feb7f2e71f93de74f29bd259cb9ff055415a0d8e75dabc8350b540cd1feaa` |

两个 HWarm64 软件包在同一台 Ubuntu 24.04 ARM64 虚拟机中先后启动。虚拟机分配 2 个 vCPU、4 GiB 内存，软件路径与数据库目录分别为 `/srv/catalog/bin` 和 `/srv/catalog/data`。每次均独立建库，使用相同的 `CHARSET=1`、`LOG_SIZE=256`、`BUFFER=128` 和 `PORT_NUM=5420`。构建标识由运行中的 `V$VERSION` 核对，Pack 号由同一软件包的 `dminit HELP` 核对。

可在对应构建上执行以下只读查询复核清单。

```sql
SELECT * FROM V$VERSION;
SELECT COUNT(*), COUNT(DISTINCT PARA_NAME), COUNT(DEFAULT_VALUE)
FROM V$DM_INI;
SELECT PARA_NAME AS NAME, DEFAULT_VALUE
FROM V$DM_INI ORDER BY PARA_NAME;
```

采集时对非 NULL 默认值按字节进行十六进制导出，再按 UTF-8 解码写入 CSV，避免命令行排版改变值。CSV 行数、唯一参数名数和 NULL 数均已与数据库查询核对。两份清单都没有长度为零的非 NULL 值，因此 CSV 空字段均对应原视图中的 SQL NULL，按「待核实」展示。清单按具体构建和平台使用。

## 用 DuckDB 查询版本和参数

[versions.duckdb](versions.duckdb) 是可以直接查询的快照。以下命令从项目根目录运行，在已安装 DuckDB 命令行工具的机器上以只读模式打开。也可以用 Python 连接，示例为 `duckdb.connect("catalogs/versions.duckdb", read_only=True)`。

```sh
duckdb -readonly catalogs/versions.duckdb
```

先列出版本并核实构建标识、平台和来源，再从 `version` 列复制完整版本号。查询特定参数的所有记录时，可以看到默认值是否为 SQL NULL。

```sql
SELECT version, build_id, platform, source FROM versions ORDER BY build_id;

SELECT version, parameter_name, default_value
FROM parameter_defaults
WHERE parameter_name = 'CAST_DIGIT_MODE'
ORDER BY version;
```

表宏 `compare_versions(低版本, 高版本)` 按参数名对齐两份清单，省略两侧已知且相同的值。以下查询选出默认值已变的参数。

```sql
SELECT parameter_name, low_default_value, high_default_value
FROM compare_versions(
    'V8.1.4.80-Build(2025.07.28-285229)ENT Pack24',
    'V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'
)
WHERE change_kind = '已变'
ORDER BY parameter_name;
```

| parameter_name | low_default_value | high_default_value |
| --- | --- | --- |
| CAST_DIGIT_MODE | 1 | 0 |
| CHAR_CHECK_INTEGRATED | 0 | 1 |

去掉 `WHERE` 并选择 `change_kind` 列即可查看完整清单，也可以按类别计数。

```sql
SELECT change_kind, count(*) AS parameter_count
FROM compare_versions(
    'V8.1.4.80-Build(2025.07.28-285229)ENT Pack24',
    'V8.1.4.116-Build(2025.09.09-292243)ENT Pack6'
)
GROUP BY change_kind
ORDER BY change_kind;
```

这对构建有 3 项「仅低」、19 项「仅高」、2 项「已变」和 42 项「待核实」。「仅低」或「仅高」表示某侧缺少这个参数名，该侧值显示为 SQL NULL。「待核实」表示两侧都有此参数，但至少一侧的默认值为 SQL NULL。默认值以文本保存；字符串 `'0'` 是已知默认值。实例导出值不参与上述查询。

## 新增达梦构建

正式目录只接收可核验的默认参数清单。只有说明、版本号或测试样本时不收录；测试用的第三构建单独放在 `tests/fixtures/third-build/`。

1. 使用对应的达梦发行包建库，在该构建上核实完整版本号、构建标识和默认值来源。用上文查询记录参数总数、唯一名称数和 SQL NULL 数。把平台、包名、采集条件和复核结果补入来源记录。
2. 在本目录存放 UTF-8 编码的 CSV，表头为 `NAME,DEFAULT_VALUE`，每个参数只出现一次，名称使用大写英文字母、数字和下划线。保留值的原始文本。空字段表示 SQL NULL。若新构建含有非 NULL 的空字符串，先扩展存档编码以区分两者，再收录该构建。
3. 在 [versions.csv](versions.csv) 增加一行。按现有表头记录完整版本号 `version`、构建标识 `build_id`、`platform` 和 `source`，以及达梦安装包文件名 `package`、清单文件名 `snapshot` 和二者各自的 SHA-256。可用 `shasum -a 256 文件名` 计算文件摘要。
4. 在项目根目录用以下命令重建快照、校验数据库，再运行 SQL 和 Rust 测试。将存档 CSV、版本登记、采集记录及已校验的 DuckDB 快照一起提交。

```sh
python3.12 -m venv target/catalog-venv
. target/catalog-venv/bin/activate
python3 -m pip install duckdb==1.4.4
python3 catalogs/manage.py rebuild
python3 catalogs/manage.py check
python3 -m unittest discover -s tests -p 'test_catalog.py'
cargo test --locked
```

`rebuild` 根据版本登记和各版本的存档 CSV 生成 `catalogs/versions.duckdb`。新库通过校验后才会替换已有快照。日常核对直接运行只读的 `check`。它校验清单文件的 SHA-256，对照 `schema.sql` 检查表和宏，并逐条核对版本元数据及参数默认值。Rust CLI 构建时从同一份版本登记和 CSV 生成静态表，运行时无需安装 DuckDB。

若有可核验的构建专属说明，在 `note-sources.tsv` 增加对应构建的出处行，在 `parameter-notes.tsv` 用相同的 `reference` 记录参数说明；无需修改 JS 或 Rust。更新内置构建或参数说明后，运行 `python3 scripts/build_web_catalog.py` 同步网页数据，使用 `--check` 检查生成结果。
