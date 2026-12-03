mod format;

pub use format::Counts;
use format::Rows;

use crate::{catalog, input, manager, releases};
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

type Entries<'a> = Cow<'a, [(&'a str, Option<&'a str>)]>;

const BUNDLE_HEADER: &str = "DM-UPGRADE-DEFAULTS 1";

fn entries(rows: &Rows) -> impl Iterator<Item = (&str, Option<&str>)> {
    rows.iter()
        .map(|(name, value)| (name.as_str(), value.as_deref()))
}

pub const UNVERIFIED: &str = "清单完整性未核实";
pub fn verification_label(verified: bool) -> &'static str {
    if verified {
        "已核对采集统计"
    } else {
        UNVERIFIED
    }
}

pub enum Snapshot {
    Builtin(&'static catalog::Catalog),
    Local(PathBuf, Rows, bool),
}

impl Snapshot {
    pub fn source(&self) -> Cow<'_, str> {
        match self {
            Self::Builtin(c) => Cow::Borrowed(c.source),
            Self::Local(path, ..) => path.to_string_lossy(),
        }
    }

    pub fn verified(&self) -> bool {
        !matches!(self, Self::Local(_, _, false))
    }

    pub fn entries(&self) -> Entries<'_> {
        match self {
            Self::Builtin(c) => Cow::Borrowed(c.defaults),
            Self::Local(_, rows, _) => Cow::Owned(entries(rows).collect()),
        }
    }
}

fn path(dir: &Path, number: &str) -> PathBuf {
    dir.join("defaults").join(format!("{number}.csv"))
}

/// An embedded snapshot remains usable even when the plugin data directory is unavailable.
pub fn find(build: &releases::Build, data_dir: Option<&Path>) -> Result<Option<Snapshot>, String> {
    let number = build.number();
    if let Some(catalog) = catalog::find(&number) {
        return Ok(Some(Snapshot::Builtin(catalog)));
    }
    let path = match data_dir {
        Some(dir) => path(dir, &number),
        None => path(&manager::plugin_data_dir()?, &number),
    };
    match File::open(&path) {
        Ok(file) => {
            let rows = format::read(file, false).map_err(|e| format!("{}：{e}", path.display()))?;
            let verified = checked_counts(&path, Counts::actual(&rows))?;
            Ok(Some(Snapshot::Local(path, rows, verified)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "读取 {} 失败：{}",
            path.display(),
            crate::diagnostic::io_error(&e)
        )),
    }
}

pub fn local_numbers(dir: &Path) -> Result<Vec<String>, String> {
    let dir = dir.join("defaults");
    let fail = |e: io::Error| {
        format!(
            "读取 {} 失败：{}",
            dir.display(),
            crate::diagnostic::io_error(&e)
        )
    };
    let files = match fs::read_dir(&dir) {
        Ok(files) => files,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(fail(e)),
    };
    let mut numbers = Vec::new();
    for file in files {
        let file = file.map_err(fail)?;
        if let Some(number) = file
            .file_name()
            .to_str()
            .and_then(|s| s.strip_suffix(".csv"))
        {
            numbers.push(number.to_owned());
        }
    }
    Ok(numbers)
}

pub fn import_bundle(reader: impl Read) -> Result<String, String> {
    let mut input = BufReader::new(reader);
    let build = input::bundle_build(&mut input, BUNDLE_HEADER)?;
    let counts = input::bundle_line(&mut input)?.parse::<Counts>()?;
    let rows = format::read(input, true)?;
    store(&build, rows, Some(counts))
}

pub fn import(
    build: &releases::Build,
    reader: impl Read,
    expected: Option<Counts>,
) -> Result<String, String> {
    store(build, format::read(reader, false)?, expected)
}

impl Counts {
    fn receipt(self, action: &str, number: &str, verified: bool) -> String {
        format!(
            "{action} {number}：{} 项默认参数（唯一参数名 {}，NULL {}）；{}\n",
            self.total,
            self.unique,
            self.nulls,
            verification_label(verified)
        )
    }
}

fn store(build: &releases::Build, rows: Rows, expected: Option<Counts>) -> Result<String, String> {
    let number = build.number();
    let actual = Counts::actual(&rows);
    if let Some(counts) = expected {
        counts.check(actual)?;
    }
    let conflict = || format!("{number} 已有不同的默认参数清单，已保留原记录");
    if let Some(catalog) = catalog::find(&number) {
        return if entries(&rows).eq(catalog.defaults.iter().copied()) {
            Ok(actual.receipt("已有相同清单", &number, true))
        } else {
            Err(conflict())
        };
    }

    let dest = path(&manager::plugin_data_dir()?, &number);
    let action = if publish_csv(&dest, &rows)? {
        "已导入"
    } else {
        let file = File::open(&dest).map_err(|err| write_error(&dest, err))?;
        if format::read(file, false)? != rows {
            return Err(conflict());
        }
        "已有相同清单"
    };
    // Publishing counts after the CSV makes a partial import safe to retry.
    let verified = checked_counts(&dest, actual)?;
    if expected.is_some() && !verified {
        publish_counts(&dest, actual)?;
    }
    Ok(actual.receipt(action, &number, verified || expected.is_some()))
}

fn write_error(dest: &Path, error: io::Error) -> String {
    format!(
        "写入 {} 失败：{}",
        dest.display(),
        crate::diagnostic::io_error(&error)
    )
}

/// Returns false if another import already published the immutable snapshot.
fn publish_csv(dest: &Path, rows: &Rows) -> Result<bool, String> {
    let parent = dest.parent().expect("defaults directory");
    let fail = |err| write_error(dest, err);
    fs::create_dir_all(parent).map_err(fail)?;
    let mut file = NamedTempFile::new_in(parent).map_err(fail)?;
    {
        let mut csv = csv::Writer::from_writer(file.as_file_mut());
        format::write(&mut csv, rows).map_err(crate::diagnostic::csv_error)?;
        csv.flush().map_err(fail)?;
    }
    file.as_file().sync_all().map_err(fail)?;
    match file.persist_noclobber(dest) {
        Ok(_) => Ok(true),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(fail(e.error)),
    }
}

fn publish_counts(dest: &Path, actual: Counts) -> Result<(), String> {
    let parent = dest.parent().expect("defaults directory");
    let fail = |err| write_error(dest, err);
    let mut file = NamedTempFile::new_in(parent).map_err(fail)?;
    writeln!(file, "{actual}").map_err(fail)?;
    file.as_file().sync_all().map_err(fail)?;
    file.persist(dest.with_extension("counts"))
        .map_err(|e| fail(e.error))?;
    Ok(())
}

fn checked_counts(path: &Path, actual: Counts) -> Result<bool, String> {
    let counts_path = path.with_extension("counts");
    match fs::read_to_string(&counts_path) {
        Ok(text) => {
            text.parse::<Counts>()
                .and_then(|counts| counts.check(actual))
                .map_err(|e| format!("{}：{e}", counts_path.display()))?;
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!(
            "读取 {} 失败：{}",
            counts_path.display(),
            crate::diagnostic::io_error(&e)
        )),
    }
}
