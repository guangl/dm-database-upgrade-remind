# GitHub 仓库与发布指南

仓库接受 Rust 源码安装，也通过 GitHub Releases 提供编译好的程序。下文中的 `OWNER/REPO` 代表实际项目地址。示例使用 Bash 或 Zsh，版本标签示例为 `v0.1.0`。

## 首次连接仓库

在 GitHub 上创建目标仓库时，选择所需可见性。已有远端仓库时，先核对其默认分支与历史。对于已有本地提交、尚未配置远端的项目，可以用以下命令连接一个**空**的目标仓库，并以当前提交初始化远端 `main`。

```sh
repo='OWNER/REPO'
git remote add origin "https://github.com/${repo}.git"
git push origin HEAD:main
```

已有 `origin` 的克隆可用 `git remote get-url origin` 核实地址。GitHub 仓库需启用 Actions，发布作业需要 `contents: write` 权限。

## 提交变更与持续集成

从最新的默认分支创建工作分支，将改动推送后发起 PR。以下示例假定包含改动的工作分支已经提交。

```sh
git push -u origin HEAD
gh pr create --base main --fill
gh pr checks --watch
```

仓库中的 `.github/workflows/ci.yml` 在分支推送和 PR 时运行，支持在 Actions 页面手动运行。Linux、macOS 和 Windows 分别运行锁定依赖的测试。Linux 额外检查格式、Clippy 和行覆盖率，低于 95% 会失败。工作流可被标签发布复用。[GitHub 可复用工作流说明](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows)

在装有 rustup 的开发机上可复现以下检查。

```sh
rustup component add rustfmt clippy llvm-tools-preview
cargo install cargo-llvm-cov --version 0.8.7 --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo llvm-cov --locked --all-targets --fail-under-lines 95 --summary-only
```

增加内置达梦版本时，将清单、完整构建标识和采集依据一并提交，更新 `src/catalog.rs` 和来源文档。发布插件新版本时，更新 `Cargo.toml` 的包版本并运行 `cargo check`，把相应的 `Cargo.lock` 变更纳入 PR。插件的 `--version` 和元数据均读取 Cargo 包版本，达梦数据库的版本号独立保存在内置清单中。

## 发布版本

在已合并并通过 CI 的提交上创建标签。下面从 Cargo 元数据读取版本，避免手抄标签。已发布同一版本时，应先准备下一版本的变更。

```sh
git fetch origin main
git switch --detach origin/main
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "dm_upgrade_remind") | .version')
git tag -a "v${version}" -m "dm_upgrade_remind ${version}"
git push origin "v${version}"
gh run list --workflow release.yml
```

仓库中的 `.github/workflows/release.yml` 由 `v*` 标签触发，校验标签与包版本并运行 CI。三个平台都完成打包后，Release 才发布。维护者可在 Actions 页面查看失败的作业并重跑。[GitHub CLI Release 命令](https://cli.github.com/manual/gh_release_create)

| 目标平台 | Release 中的文件 |
| --- | --- |
| Linux x86_64（GNU） | `dm_upgrade_remind-v<VERSION>-x86_64-unknown-linux-gnu.tar.gz` |
| macOS Apple Silicon | `dm_upgrade_remind-v<VERSION>-aarch64-apple-darwin.tar.gz` |
| Windows x86_64 | `dm_upgrade_remind-v<VERSION>-x86_64-pc-windows-msvc.zip` |
| 三个压缩包的 SHA-256 | `SHA256SUMS` |

## 下载、校验和使用

示例在新的下载目录中获取 macOS Apple Silicon 发行包。Linux 用户可将 `target` 改为 `x86_64-unknown-linux-gnu`。

```sh
repo='OWNER/REPO'
tag=v0.1.0
target=aarch64-apple-darwin
base="dm_upgrade_remind-${tag}-${target}"
archive="${base}.tar.gz"
gh release download "$tag" --repo "$repo" --pattern "$archive" --pattern SHA256SUMS
awk -v file="$archive" '$2 == file {print; found=1} END {if (!found) exit 1}' SHA256SUMS > selected.sha256 &&
  shasum -a 256 -c selected.sha256 &&
  tar -xzf "$archive"
"./${base}/dm_upgrade_remind" --list-versions
```

Windows 用户下载对应 ZIP 和 `SHA256SUMS`，用 PowerShell 的 `Get-FileHash -Algorithm SHA256 <文件路径>` 核对清单中对应行，再用 `Expand-Archive` 解压，运行包内的 `dm_upgrade_remind.exe --list-versions`。源码安装、固定提交安装和插件升级见[命令与参数参考](cli.md)。
