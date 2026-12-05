use crate::{config, diagnostic};
use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub(super) fn open(path: &Path) -> Result<Box<dyn Read>, String> {
    if config::is_stream(path) {
        return Ok(Box::new(io::stdin().lock()));
    }
    let file = File::open(path).map_err(|err| {
        format!(
            "无法打开 {}：{}",
            path.display(),
            diagnostic::io_error(&err)
        )
    })?;
    Ok(Box::new(file))
}

pub(super) fn label(path: &Path) -> Cow<'_, str> {
    if config::is_stream(path) {
        "标准输入".into()
    } else {
        path.to_string_lossy()
    }
}

pub(super) fn read<T>(
    path: &Path,
    parse: impl FnOnce(Box<dyn Read>) -> Result<T, String>,
) -> Result<T, String> {
    let reader = open(path)?;
    parse(reader).map_err(|err| {
        if config::is_stream(path) {
            format!("读取标准输入失败：{err}")
        } else {
            format!("读取 {} 失败：{err}", path.display())
        }
    })
}

#[cfg(unix)]
pub(super) fn stdin_is_pipe() -> bool {
    use std::os::unix::fs::FileTypeExt;
    same_file::Handle::stdin()
        .and_then(|handle| handle.as_file().metadata())
        .is_ok_and(|meta| meta.file_type().is_fifo() || meta.file_type().is_socket())
}

#[cfg(not(unix))]
pub(super) fn stdin_is_pipe() -> bool {
    false
}
