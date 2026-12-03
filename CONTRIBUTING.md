# 参与 dm-database-upgrade-remind

可以从复核一个参数、补充一个达梦构建，或改进 CLI 的错误提示开始。提交前先查找已有的 [Issues](https://github.com/guangl/dm-database-upgrade-remind/issues)。日常使用问题也可以在 Issues 中提问。涉及安全问题时，请按[安全报告说明](SECURITY.md)联系维护者。

## 复现 CLI 问题

请记录工具版本、操作系统、完整达梦构建号，以及能触发问题的最短命令。比较结果有误时，选一个参数说明预期值、实际值和依据。涉及实例 CSV 时，用虚构值构造最小样本，保留原有列名和编码即可。

## 提交修改

1. Fork 仓库，从最新的 `main` 创建工作分支。先运行下面的测试，确认本地可以构建。
2. CLI 行为有变时，在 `tests/cli.rs` 或相应模块补充能覆盖该行为的用例，同时更新[命令参考](docs/cli.md)。用户可见的变更记入[更新日志](CHANGELOG.md)的「未发布」区。
3. 新增或修正版本参数时，按[清单维护步骤](catalogs/README.md#新增达梦构建)提供构建来源、CSV 和校验后的 DuckDB 快照。请保留 SQL NULL 与已知默认值的区别。
4. 向上游 `main` 提交 PR，写明改动缘由、验证命令和结果。修复已有 Issue 时附上编号。

在仓库根目录使用稳定版 Rust 工具链运行：

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

网页回归测试使用已安装的 Google Chrome。在 Python 虚拟环境中安装 `playwright==1.56.0` 后，运行 `python tests/test_web_review.py`；测试会离线打开网页，并仅在临时目录中加入第三构建、生成 Rust 报告。

涉及参数库时还需运行快照校验和 SQL 测试，命令见[清单维护步骤](catalogs/README.md#新增达梦构建)。CI 另行检查跨平台测试和覆盖率，详见[仓库与发布指南](docs/github.md)。

参与讨论、评审和协作时请遵守[行为准则](CODE_OF_CONDUCT.md)。
