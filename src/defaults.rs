use crate::{catalog, input, manager, releases};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read};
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

pub enum Snapshot {
    Builtin(&'static catalog::Catalog),
    Local(PathBuf, Rows),
}

impl Snapshot {
    pub fn source(&self) -> Cow<'_, str> {
        match self {
            Self::Builtin(c) => Cow::Borrowed(c.source),
            Self::Local(path, _) => path.to_string_lossy(),
        }
    }

    pub fn entries(&self) -> Entries<'_> {
        match self {
            Self::Builtin(c) => Cow::Borrowed(c.defaults),
            Self::Local(_, rows) => Cow::Owned(entries(rows).collect()),
        }
    }
}

fn path(dir: &Path, build: &releases::Build) -> PathBuf {
    dir.join("defaults").join(format!("{}.csv", build.number()))
}

pub fn find(number: &str) -> Result<Option<Snapshot>, String> {
    let Ok(build) = releases::parse(number) else {
        return Ok(None);
    };
    if let Ok(c) = catalog::find(&build.number()) {
        return Ok(Some(Snapshot::Builtin(c)));
    }
    let path = path(&manager::plugin_data_dir()?, &build);
    match File::open(&path) {
        Ok(file) => Ok(Some(Snapshot::Local(
            path.clone(),
            parse(file).map_err(|e| format!("{}：{e}", path.display()))?,
        ))),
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

pub fn import(build: &releases::Build, reader: impl Read) -> Result<String, String> {
    let rows = parse(reader)?;
    let number = build.number();
    let same = format!("已有相同清单：{number}（{} 项）\n", rows.len());
    let conflict = format!("{number} 已有不同的默认参数清单，已保留原记录");
    if let Ok(c) = catalog::find(&number) {
        return if entries(&rows).eq(c.defaults.iter().copied()) {
            Ok(same)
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
    match file.persist_noclobber(&dest) {
        Ok(_) => Ok(format!("已导入 {number}：{} 项默认参数\n", rows.len())),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            if parse(File::open(&dest).map_err(fail)?)? == rows {
                Ok(same)
            } else {
                Err(conflict)
            }
        }
        Err(e) => Err(fail(e.error)),
    }
}
