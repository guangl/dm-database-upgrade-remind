# GitHub 仓库与发布指南

本项目在 GitHub 上的仓库是 `guangl/dm-database-upgrade-remind`。版本发布后，可从 Release 下载预编译的程序。首次发布前，可按下文从源码构建。以下命令适用于 Bash 或 Zsh。[项目仓库](https://github.com/guangl/dm-database-upgrade-remind) · [发行版本](https://github.com/guangl/dm-database-upgrade-remind/releases)

## GitHub Pages

首页从 `main` 分支的 `/docs` 自动部署。浏览器中的构建对比来自 `docs/assets/catalog.js`，页面下方的使用手册位于 `docs/index.html`。变更内置清单后运行 `python3 scripts/build_web_catalog.py` 更新网页数据，用 `python3 scripts/build_web_catalog.py --check` 验证。修改 CLI 用法时，同步更新使用手册和命令参考。合并后可在 Actions 的 **pages build and deployment** 确认部署提交，并打开首页核对示例。[项目首页](https://guangl.github.io/dm-database-upgrade-remind/) · [命令参考](cli.md)

## 获取源码

```sh
git clone https://github.com/guangl/dm-database-upgrade-remind.git
cd dm-database-upgrade-remind
cargo build --release --locked
./target/release/dm-database-upgrade-remind --version
```

已有本地克隆时，可用 `git remote get-url origin` 核实来源。GitHub 仓库需要启用 Actions，发布作业需要 `contents: write` 权限。

## 提交变更与持续集成

从最新的默认分支创建工作分支，将改动推送后发起 PR。以下示例假定包含改动的工作分支已经提交。

```sh
git push -u origin HEAD
gh pr create --base main --fill
gh pr checks --watch
```

仓库中的 `.github/workflows/ci.yml` 在分支推送和 PR 时运行，支持在 Actions 页面手动运行。Linux、macOS 和 Windows 分别运行锁定依赖的测试。Linux 还核对 DuckDB 快照与来源 CSV、运行 SQL 回归测试，并检查格式、Clippy 和 Rust 行覆盖率。行覆盖率低于 95% 会失败。工作流可被标签发布复用。[GitHub 可复用工作流说明](https://docs.github.com/en/actions/how-tos/reuse-automations/reuse-workflows)

在装有 rustup 的开发机上可复现以下检查。

```sh
rustup component add rustfmt clippy llvm-tools-preview
cargo install cargo-llvm-cov --version 0.8.7 --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo llvm-cov --locked --all-targets --fail-under-lines 95 --summary-only
```

增加达梦构建时，将存档 CSV、`catalogs/versions.csv` 的登记记录、采集依据与重建后的 `catalogs/versions.duckdb` 一起提交，保证 CLI 和 SQL 用户查询到同一批记录。PR 前运行快照校验、SQL 和 Rust 测试。[新增达梦构建的步骤](../catalogs/README.md#新增达梦构建)

发布插件新版本时，将 `Cargo.toml` 和 `dm-plugin.toml` 的 `version` 更新为同一版本，运行 `cargo check` 并提交对应的 `Cargo.lock` 变更。发布工作流会从解压后的发行包运行 CLI，核对版本号，并检查插件返回的 ID 和版本是否与随包清单一致。达梦数据库的版本号独立保存在内置清单中。

## 发布版本

在发布 PR 中，将[更新日志](https://github.com/guangl/dm-database-upgrade-remind/blob/main/CHANGELOG.md)的「未发布」条目移至对应的版本和日期标题下，并为后续变更保留「未发布」区。发行包附带该日志，Release 页面提供对应标签的日志链接及 GitHub 自动生成的变更说明。

在已合并并通过 CI 的提交上创建标签。下面从 Cargo 元数据读取版本，避免手抄标签。已发布同一版本时，应先准备下一版本的变更。

```sh
git fetch origin main
git switch --detach origin/main
version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "dm-database-upgrade-remind") | .version')
git tag -a "v${version}" -m "dm-database-upgrade-remind ${version}"
git push origin "v${version}"
gh run list --workflow release.yml
```

仓库中的 `.github/workflows/release.yml` 由 `v*` 标签触发，校验标签与包版本并运行 CI。每个目标平台都要解压自己的发行包，校验程序版本，并用随包配置生成示例评审报告。全部通过后才发布 Release。维护者可在 Actions 页面查看失败的作业并重跑。[GitHub CLI Release 命令](https://cli.github.com/manual/gh_release_create)

| 目标平台 | Release 中的文件 |
| --- | --- |
| Linux x86_64（GNU） | `dm-database-upgrade-remind-v<VERSION>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64（静态链接 musl） | `dm-database-upgrade-remind-v<VERSION>-aarch64-unknown-linux-musl.tar.gz` |
| macOS Apple Silicon | `dm-database-upgrade-remind-v<VERSION>-aarch64-apple-darwin.tar.gz` |
| Windows x86_64 | `dm-database-upgrade-remind-v<VERSION>-x86_64-pc-windows-msvc.zip` |

## 下载、校验和使用

以下示例使用 GitHub CLI 和 jq，在新的下载目录中获取 macOS Apple Silicon 发行包，并与 GitHub 记录的 SHA-256 核对。Linux 用户可运行 `uname -m` 查看运行工具的机器架构。输出 `x86_64` 时将 `target` 改为 `x86_64-unknown-linux-gnu`，输出 `aarch64` 时改为 `aarch64-unknown-linux-musl`。v0.1.1 及更早版本的 Linux 发行包仅提供 x86_64。

```sh
repo='guangl/dm-database-upgrade-remind'
tag=$(gh release view --repo "$repo" --json tagName --jq .tagName)
target=aarch64-apple-darwin
binary=dm-database-upgrade-remind
case "$tag" in v0.1.[0-3]) binary=dm-upgrade-remind ;; esac
base="${binary}-${tag}-${target}"
archive="${base}.tar.gz"
gh release download "$tag" --repo "$repo" --pattern "$archive" &&
  digest=$(gh release view "$tag" --repo "$repo" --json assets |
    jq -er --arg name "$archive" '.assets[] | select(.name == $name) | .digest') &&
  actual=$(shasum -a 256 "$archive") &&
  if [ "$digest" = "sha256:${actual%% *}" ]; then
    tar -xzf "$archive" && "./${base}/${binary}" --list-versions
  else
    echo "SHA-256 校验失败：$archive" >&2
    false
  fi
```

Windows 用户下载对应的 ZIP，用 PowerShell 运行 `Get-FileHash -Algorithm SHA256 <文件路径>`，将结果与 Release 页面该 ZIP 的 `sha256:` 后的值核对（忽略大小写）。匹配后用 `Expand-Archive` 解压，运行包内的 `dm-database-upgrade-remind.exe --list-versions`。源码安装、固定提交安装和插件升级见[命令与参数参考](cli.md)。
