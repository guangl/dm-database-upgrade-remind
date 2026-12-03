use std::env;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::NamedTempFile;

pub const PLUGIN_ID: &str = "@guangl/dm-database-upgrade-remind";
const PREVIOUS_PLUGIN_ID: &str = "@guangl/upgrade-remind";
const LEGACY_DIR: &str = "dm-upgrade-remind";
const LEGACY_CONFIG: &str = "dm-upgrade-remind.toml";
const DATABASE: &[u8] = include_bytes!("../catalogs/versions.duckdb");

fn explicit_home() -> Result<Option<PathBuf>, String> {
    match env::var_os("DAMENG_CLI_HOME") {
        Some(home) if home.is_empty() => Err("DAMENG_CLI_HOME 不能为空".into()),
        other => Ok(other.map(PathBuf::from)),
    }
}

pub(crate) fn xdg_root(name: &str, fallback: &str) -> Option<PathBuf> {
    let absolute = |key| {
        env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute(name).or_else(|| {
        let home = absolute("HOME");
        #[cfg(windows)]
        let home = home.or_else(|| absolute("USERPROFILE"));
        home.map(|path| path.join(fallback))
    })
}

fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!(
            "无法检查 {}：{}",
            path.display(),
            crate::diagnostic::io_error(&err)
        )),
    }
}

fn first_existing(paths: impl IntoIterator<Item = PathBuf>) -> Result<Option<PathBuf>, String> {
    for path in paths {
        if exists(&path)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub fn review_config(explicit: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    if explicit.is_some() {
        return Ok(explicit);
    }
    let local = PathBuf::from(crate::config::DEFAULT_CONFIG);
    if let Some(path) = first_existing([local.clone(), PathBuf::from(LEGACY_CONFIG)])? {
        return Ok(Some(path));
    }
    if let Some(dir) = env::var_os("DM_PLUGIN_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.is_absolute() {
            return Err("DM_PLUGIN_CONFIG_DIR 需要绝对路径".into());
        }
        let path = dir.join("config.toml");
        return Ok(exists(&path)?.then_some(path));
    }
    let root = if let Some(root) = explicit_home()? {
        root
    } else {
        let Some(base) = xdg_root("XDG_CONFIG_HOME", ".config") else {
            return Ok(None);
        };
        let current = base.join("dm-cli");
        let legacy = base.join("dameng_cli");
        if !exists(&current.join("config.toml"))? && exists(&legacy.join("config.toml"))? {
            legacy
        } else {
            current
        }
    };
    first_existing([
        root.join(PLUGIN_ID).join("config.toml"),
        root.join(PREVIOUS_PLUGIN_ID).join("config.toml"),
        root.join(local),
        root.join(LEGACY_CONFIG),
    ])
}

fn data_root() -> Result<PathBuf, String> {
    match Command::new("dm-cli")
        .args(["config", "--path", "data"])
        .output()
    {
        Ok(output) if output.status.success() => {
            let text =
                std::str::from_utf8(&output.stdout).map_err(|_| "dm-cli 数据目录不是 UTF-8")?;
            let mut lines = text.lines();
            let path = Path::new(lines.next().unwrap_or_default());
            if !path.is_absolute() || lines.next().is_some() {
                return Err("dm-cli config --path data 需要返回一行绝对路径".into());
            }
            Ok(path.to_owned())
        }
        Ok(output) => Err(format!(
            "dm-cli config --path data 失败（{}）：{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )),
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if let Some(root) = explicit_home()? {
                return std::path::absolute(root).map_err(|err| crate::diagnostic::io_error(&err));
            }
            xdg_root("XDG_DATA_HOME", ".local/share")
                .map(|root| root.join("dm-cli/data"))
                .ok_or_else(|| "找不到数据目录，请设置 DAMENG_CLI_HOME 或 XDG_DATA_HOME".into())
        }
        Err(err) => Err(format!(
            "无法启动 dm-cli：{}",
            crate::diagnostic::io_error(&err)
        )),
    }
}

fn verify_existing(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_file() && metadata.len() == DATABASE.len() as u64 && fs::read(path)? == DATABASE
    {
        Ok(())
    } else {
        Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "目标已存在且不是相同内容的数据库文件",
        ))
    }
}

fn publish(path: &Path) -> io::Result<()> {
    match verify_existing(path) {
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        result => return result,
    }
    let directory = path
        .parent()
        .expect("database filename always has a parent");
    fs::create_dir_all(directory)?;
    let mut temporary = NamedTempFile::new_in(directory)?;
    temporary.write_all(DATABASE)?;
    temporary.as_file().sync_all()?;
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(err) if err.error.kind() == ErrorKind::AlreadyExists => verify_existing(path),
        Err(err) => Err(err.error),
    }
}

pub fn plugin_data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("DM_PLUGIN_DATA_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.is_absolute() {
            return Err("DM_PLUGIN_DATA_DIR 需要绝对路径".into());
        }
        return Ok(dir);
    }
    let root = data_root()?;
    let scoped = root.join(PLUGIN_ID);
    Ok(first_existing([
        scoped.clone(),
        root.join(PREVIOUS_PLUGIN_ID),
        root.join(LEGACY_DIR),
    ])?
    .unwrap_or(scoped))
}

pub fn install_data() -> Result<PathBuf, String> {
    let path = plugin_data_dir()?.join("versions.duckdb");
    publish(&path).map_err(|err| {
        format!(
            "安装 {} 失败：{}",
            path.display(),
            crate::diagnostic::io_error(&err)
        )
    })?;
    Ok(path)
}
