use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

struct FilePath {
    path: PathBuf,
    exists: bool,
}

impl FilePath {
    fn resolve(path: &Path) -> io::Result<Self> {
        match fs::symlink_metadata(path) {
            Ok(_) => {
                // Follow a live link to its target. A dangling link cannot be
                // treated as a fresh filename because append would follow it.
                let target = fs::canonicalize(path)?;
                if !fs::metadata(&target)?.is_file() {
                    return Err(io::Error::other("需要普通文件"));
                }
                Ok(Self {
                    path: target,
                    exists: true,
                })
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let name = path
                    .file_name()
                    .ok_or_else(|| io::Error::other("缺少文件名"))?;
                let parent = path
                    .parent()
                    .filter(|dir| !dir.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let parent = fs::canonicalize(parent)?;
                if !parent.is_dir() {
                    return Err(io::Error::other("目标父路径不是目录"));
                }
                if path
                    .as_os_str()
                    .as_encoded_bytes()
                    .last()
                    .is_some_and(|byte| *byte == b'/' || (cfg!(windows) && *byte == b'\\'))
                {
                    return Err(io::Error::other("目标以目录分隔符结尾"));
                }
                Ok(Self {
                    path: parent.join(name),
                    exists: false,
                })
            }
            Err(err) => Err(err),
        }
    }

    fn same_as(&self, other: &Self) -> io::Result<bool> {
        if self.path == other.path {
            return Ok(true);
        }
        if self.exists && other.exists {
            return same_file::is_same_file(&self.path, &other.path);
        }
        // These hosts commonly mount case-insensitive filesystems. Before a
        // file exists there is no inode to disambiguate names differing by case.
        #[cfg(any(target_os = "macos", windows))]
        if self.path.parent() == other.path.parent()
            && let (Some(a), Some(b)) = (self.path.file_name(), other.path.file_name())
        {
            return Ok(a.eq_ignore_ascii_case(b));
        }
        Ok(false)
    }
}

pub fn check_paths(
    config: Option<&Path>,
    instance: Option<&Path>,
    output: Option<&Path>,
    log: Option<&Path>,
    checklist: Option<&Path>,
) -> Result<(), String> {
    if output.is_none() && log.is_none() && checklist.is_none() {
        return Ok(());
    }
    let stdin = instance
        .filter(|path| crate::config::is_stream(path))
        .map(|_| same_file::Handle::stdin())
        .transpose()
        .map_err(|err| format!("无法检查标准输入：{}", crate::diagnostic::io_error(&err)))?;
    let instance = instance.filter(|path| !crate::config::is_stream(path));
    let mut paths = Vec::new();
    for (label, path, writable) in [
        ("配置", config, false),
        ("实例 CSV", instance, false),
        ("报告", output, true),
        ("日志", log, true),
        ("验收清单", checklist, true),
    ] {
        let Some(path) = path else { continue };
        // Pipes and devices can supply CSV data. Since every writable target
        // must be a regular file, it cannot alias one of these inputs.
        if !writable && fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
            continue;
        }
        let resolved = FilePath::resolve(path).map_err(|err| {
            format!(
                "无法使用{label}路径 {}：{}",
                path.display(),
                crate::diagnostic::io_error(&err)
            )
        })?;
        if writable {
            if let Some(input) = &stdin
                && resolved.exists
                && same_file::Handle::from_path(&resolved.path).map_err(|err| {
                    format!("无法比较文件路径：{}", crate::diagnostic::io_error(&err))
                })? == *input
            {
                return Err(format!("{label}与标准输入路径冲突：{}", path.display()));
            }
            for (other_label, other) in &paths {
                if resolved.same_as(other).map_err(|err| {
                    format!("无法比较文件路径：{}", crate::diagnostic::io_error(&err))
                })? {
                    return Err(format!(
                        "{label}与{other_label}路径冲突：{}",
                        path.display()
                    ));
                }
            }
        }
        paths.push((label, resolved));
    }
    Ok(())
}

pub fn file_path(path: Option<&Path>) -> Option<&Path> {
    path.filter(|p| !crate::config::is_stream(p))
}

enum WriteMode {
    Replace,
    CreateNew,
}

fn write_atomic(path: &Path, text: &str, mode: WriteMode) -> io::Result<()> {
    let destination = FilePath::resolve(path)?;
    let mut file = NamedTempFile::new_in(destination.path.parent().unwrap())?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    file.as_file().sync_all()?;
    match mode {
        WriteMode::Replace => file.persist(destination.path)?,
        WriteMode::CreateNew => file.persist_noclobber(destination.path)?,
    };
    Ok(())
}

pub fn create_checklist(path: &Path, text: &str) -> Result<(), String> {
    write_atomic(path, text, WriteMode::CreateNew).map_err(|e| {
        format!(
            "创建验收清单 {} 失败：{}",
            path.display(),
            crate::diagnostic::io_error(&e)
        )
    })
}

pub fn stdout(text: &str) -> Result<(), crate::Failure> {
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
        .map_err(crate::Failure::stdout)
}

pub fn write_report(path: Option<&Path>, text: &str) -> Result<(), crate::Failure> {
    match path {
        Some(path) => write_atomic(path, text, WriteMode::Replace).map_err(|err| {
            crate::Failure::Runtime(format!(
                "写入 {} 输出失败：{}",
                path.display(),
                crate::diagnostic::io_error(&err)
            ))
        }),
        None => stdout(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn create_and_replace_whole_report() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("report");
        for text in ["长报告，有换行\n和第二行\n", "短"] {
            write_report(Some(&path), text).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn checklist_keeps_a_file_created_after_path_validation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("plan.toml");
        check_paths(None, None, None, None, Some(&path)).unwrap();
        fs::write(&path, "DBA decisions").unwrap();

        let error = create_checklist(&path, "new template").unwrap_err();
        assert!(error.contains(&format!("创建验收清单 {} 失败", path.display())));
        assert_eq!(fs::read_to_string(path).unwrap(), "DBA decisions");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn read_inputs_can_match_but_each_writer_must_be_distinct() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("input");
        let output = dir.path().join("output");
        let log = dir.path().join("log");
        fs::write(&input, "source").unwrap();
        check_paths(Some(&input), Some(&input), Some(&output), Some(&log), None).unwrap();
        for (config, instance, output, log) in [
            (Some(input.as_path()), None, Some(input.as_path()), None),
            (None, Some(input.as_path()), None, Some(input.as_path())),
            (None, None, Some(output.as_path()), Some(output.as_path())),
        ] {
            assert!(
                check_paths(config, instance, output, log, None)
                    .unwrap_err()
                    .contains("冲突")
            );
        }
        let other = dir.path().join("sub");
        fs::create_dir(&other).unwrap();
        let alias = other.join("../output");
        assert!(check_paths(None, None, Some(&output), Some(&alias), None).is_err());
        assert_eq!(fs::read_to_string(&input).unwrap(), "source");
    }

    #[test]
    fn invalid_destinations_fail_before_writing() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("existing");
        fs::write(&file, "keep").unwrap();
        for path in [
            dir.path().to_owned(),
            file.join("child"),
            dir.path().join("missing/child"),
            dir.path().join("missing/"),
            PathBuf::new(),
        ] {
            assert!(
                check_paths(None, None, None, Some(&path), None).is_err(),
                "{path:?}"
            );
            assert!(
                matches!(write_report(Some(&path), "new"), Err(crate::Failure::Runtime(message)) if message.contains("输出失败"))
            );
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn detects_hardlinks_and_follows_live_symlinks_without_replacing_them() {
        use std::os::unix::fs::symlink;
        let dir = tempdir().unwrap();
        let input = dir.path().join("input");
        let alias = dir.path().join("alias");
        let linked = dir.path().join("linked");
        let dangling = dir.path().join("dangling");
        fs::write(&input, "before").unwrap();
        fs::hard_link(&input, &alias).unwrap();
        symlink("input", &linked).unwrap();
        symlink("absent", &dangling).unwrap();
        check_paths(None, Some(Path::new("/dev/null")), Some(&input), None, None).unwrap();
        check_paths(Some(&dangling), None, None, None, None).unwrap();
        for path in [&alias, &linked, &dangling] {
            assert!(check_paths(Some(&input), None, None, Some(path), None).is_err());
        }
        assert!(write_report(Some(&dangling), "bad").is_err());
        assert!(!dir.path().join("absent").exists());
        assert!(check_paths(None, None, Some(Path::new("/dev/null")), None, None).is_err());
        write_report(Some(&linked), "after").unwrap();
        assert!(linked.is_symlink());
        assert_eq!(fs::read_to_string(input).unwrap(), "after");
        assert_eq!(fs::read_to_string(alias).unwrap(), "before");
    }

    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn case_variants_of_new_destinations_must_be_distinct() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("Report");
        let b = dir.path().join("report");
        assert!(check_paths(None, None, Some(&a), Some(&b), None).is_err());
    }
}
