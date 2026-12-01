# 内置达梦默认参数清单

以下两份清单来自 2026-12-01 在本地隔离虚拟机中运行的达梦企业版。每份清单覆盖对应构建的 `V$DM_INI` 全部记录，使用 `PARA_NAME` 和 `DEFAULT_VALUE` 两列。达梦文档将 `DEFAULT_VALUE` 定义为参数默认值。 [达梦系统管理员手册 · 动态性能视图](https://eco.dameng.com/document/dm/zh-cn/pm/dm8-admin-manual-appendix2.html)

| 清单 | 数据库完整构建 | V$VERSION 构建标识 | 记录数 | 默认值为 SQL NULL |
| --- | --- | --- | ---: | ---: |
| [8.1.4.80 Pack24](8.1.4.80-pack24.csv) | V8.1.4.80-Build(2025.07.28-285229)ENT Pack24 | 03134284368-20250728-285229-20149 | 830 | 42 |
| [8.1.4.116 Pack6](8.1.4.116-pack6.csv) | V8.1.4.116-Build(2025.09.09-292243)ENT Pack6 | 03134284404-20250909-292243-20164 | 846 | 42 |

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
