use crate::{catalog, input, manager, releases};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

type Rows = BTreeMap<String, String>;
type Entries<'a> = Cow<'a, [(&'a str, Option<&'a str>)]>;

fn parse(reader: impl Read) -> Result<Rows, String> {
    let data = input::instance(reader)?;
    if data.columns.len() != 1 || !data.columns[0].trim().eq_ignore_ascii_case("DEFAULT_VALUE") {
        return Err("默认参数 CSV 需要 NAME（或 PARA_NAME）和 DEFAULT_VALUE 两列".into());
    }
    data.rows
        .into_iter()
        .map(|(name, mut values)| {
            if !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!("无效的参数名 {name:?}"));
            }
            Ok((name, values.pop().expect("exactly one default column")))
        })
        .collect()
}

fn entries(rows: &Rows) -> impl Iterator<Item = (&str, Option<&str>)> {
    rows.iter()
        .map(|(name, value)| (name.as_str(), (!value.is_empty()).then_some(value.as_str())))
}

/// Source query counts in the order COUNT(*), COUNT(DISTINCT PARA_NAME), NULL defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    total: usize,
    unique: usize,
    nulls: usize,
}

impl std::str::FromStr for Counts {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let error = "统计格式为 总数,唯一参数名数,NULL数，例如 830,830,42";
        let mut fields = value.trim().split(',');
        let mut count = || {
            fields
                .next()
                .and_then(|s| s.trim().parse().ok())
                .ok_or(error)
        };
        let counts = Self {
            total: count()?,
            unique: count()?,
            nulls: count()?,
        };
        if fields.next().is_some() {
            return Err(error.into());
        }
        Ok(counts)
    }
}

impl std::fmt::Display for Counts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{},{}", self.total, self.unique, self.nulls)
    }
}

impl Counts {
    fn actual(rows: &Rows) -> Self {
        // Parsing rejects duplicate parameter names before constructing Rows.
        Self {
            total: rows.len(),
            unique: rows.len(),
            nulls: rows.values().filter(|v| v.is_empty()).count(),
        }
    }

    fn check(self, actual: Self) -> Result<(), String> {
        if self != actual {
            return Err(format!(
                "采集统计不匹配（总数,唯一参数名数,NULL数）：源库 {self}，CSV {actual}"
            ));
        }
        Ok(())
    }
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
        Err(e) => Err(format!("读取 {} 失败：{e}", counts_path.display())),
    }
}

pub const UNVERIFIED: &str = "清单完整性未核实";
pub const CHECKED: &str = "已核对采集统计";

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

fn path(dir: &Path, build: &releases::Build) -> PathBuf {
    dir.join("defaults").join(format!("{}.csv", build.number()))
}

pub fn find(build: &releases::Build) -> Result<Option<Snapshot>, String> {
    if let Ok(c) = catalog::find(&build.number()) {
        return Ok(Some(Snapshot::Builtin(c)));
    }
    local(&manager::plugin_data_dir()?, build)
}

pub fn local(dir: &Path, build: &releases::Build) -> Result<Option<Snapshot>, String> {
    let path = path(dir, build);
    match File::open(&path) {
        Ok(file) => {
            let rows = parse(file).map_err(|e| format!("{}：{e}", path.display()))?;
            let verified = checked_counts(&path, Counts::actual(&rows))?;
            Ok(Some(Snapshot::Local(path, rows, verified)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("读取 {} 失败：{e}", path.display())),
    }
}

pub fn local_numbers(dir: &Path) -> Result<Vec<String>, String> {
    let dir = dir.join("defaults");
    let fail = |e: io::Error| format!("读取 {} 失败：{e}", dir.display());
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

pub fn import(
    build: &releases::Build,
    reader: impl Read,
    expected: Option<Counts>,
) -> Result<String, String> {
    let rows = parse(reader)?;
    let number = build.number();
    let actual = Counts::actual(&rows);
    if let Some(counts) = expected {
        counts.check(actual)?;
    }
    let receipt = |action, verified| {
        format!(
            "{action} {number}：{} 项默认参数（唯一参数名 {}，NULL {}）；{}\n",
            actual.total,
            actual.unique,
            actual.nulls,
            if verified { CHECKED } else { UNVERIFIED }
        )
    };
    let conflict = format!("{number} 已有不同的默认参数清单，已保留原记录");
    if let Ok(c) = catalog::find(&number) {
        return if entries(&rows).eq(c.defaults.iter().copied()) {
            Ok(receipt("已有相同清单", true))
        } else {
            Err(conflict)
        };
    }
    let dir = manager::plugin_data_dir()?;
    let dest = path(&dir, build);
    let parent = dest.parent().expect("defaults directory");
    let fail = |e: io::Error| format!("写入 {} 失败：{e}", dest.display());
    fs::create_dir_all(parent).map_err(fail)?;
    let mut file = NamedTempFile::new_in(parent).map_err(fail)?;
    {
        let mut csv = csv::Writer::from_writer(file.as_file_mut());
        csv.write_record(["NAME", "DEFAULT_VALUE"])
            .map_err(|e| e.to_string())?;
        for (name, value) in &rows {
            csv.write_record([name, value]).map_err(|e| e.to_string())?;
        }
        csv.flush().map_err(fail)?;
    }
    file.as_file().sync_all().map_err(fail)?;
    let action = match file.persist_noclobber(&dest) {
        Ok(_) => "已导入",
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            if parse(File::open(&dest).map_err(fail)?)? != rows {
                return Err(conflict);
            }
            "已有相同清单"
        }
        Err(e) => return Err(fail(e.error)),
    };
    // Publish counts after the immutable CSV. An interrupted import can only
    // leave an unverified CSV, and retrying the same import completes it.
    let verified = checked_counts(&dest, actual)?;
    if expected.is_some() && !verified {
        let mut counts = NamedTempFile::new_in(parent).map_err(fail)?;
        writeln!(counts, "{actual}").map_err(fail)?;
        counts.as_file().sync_all().map_err(fail)?;
        counts
            .persist(dest.with_extension("counts"))
            .map_err(|e| fail(e.error))?;
    }
    Ok(receipt(action, verified || expected.is_some()))
}
