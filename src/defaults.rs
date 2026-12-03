mod format;

pub use format::Counts;
use format::Rows;

use crate::{catalog, input, manager, releases};
use std::borrow::Cow;
use std::collections::BTreeMap;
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

    fn matches(&self, rows: &Rows) -> bool {
        match self {
            Self::Builtin(catalog) => entries(rows).eq(catalog.defaults.iter().copied()),
            Self::Local(_, saved, _) => saved == rows,
        }
    }
}

fn path(dir: &Path, number: &str) -> PathBuf {
    dir.join("defaults").join(format!("{number}.csv"))
}

fn read_rows(path: &Path) -> Result<Rows, String> {
    let file = File::open(path).map_err(|e| {
        format!(
            "读取 {} 失败：{}",
            path.display(),
            crate::diagnostic::io_error(&e)
        )
    })?;
    format::read(file, false).map_err(|e| format!("{}：{e}", path.display()))
}

enum Lookup {
    Existing(Snapshot),
    Vacant(PathBuf),
}

/// The local snapshot filenames visible to one command, grouped by baseline.
pub(crate) struct SnapshotIndex {
    data_dir: Result<PathBuf, String>,
    names: BTreeMap<releases::Build, Vec<String>>,
    invalid_name: Option<String>,
}

impl SnapshotIndex {
    pub fn scan(data_dir: Result<PathBuf, String>) -> Result<Self, String> {
        let mut names: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut invalid_name = None;
        if let Ok(dir) = &data_dir {
            for name in local_numbers(dir)? {
                match releases::parse(&name) {
                    Ok(build) => names.entry(build).or_default().push(name),
                    Err(err) => {
                        invalid_name.get_or_insert_with(|| format!("版本记录无效 {name:?}：{err}"));
                    }
                }
            }
            // Prefer the canonical source, then legacy filenames in lexical order.
            for (build, aliases) in &mut names {
                if aliases.len() > 1 {
                    let number = build.number();
                    aliases.sort_unstable_by(|a, b| (a != &number, a).cmp(&(b != &number, b)));
                }
            }
        }
        Ok(Self {
            data_dir,
            names,
            invalid_name,
        })
    }

    pub fn local_builds(&self) -> Result<impl Iterator<Item = &releases::Build>, String> {
        // A version listing validates every filename. A lookup only examines matching files.
        if let Some(err) = &self.invalid_name {
            return Err(err.clone());
        }
        Ok(self.names.keys())
    }

    fn lookup(&self, build: &releases::Build) -> Result<Lookup, String> {
        let number = build.number();
        let mut existing = catalog::find(&number).map(Snapshot::Builtin);
        let dir = match &self.data_dir {
            Ok(dir) => dir,
            // A standalone executable can still compare its embedded snapshots without a data root.
            Err(error) => return existing.map(Lookup::Existing).ok_or_else(|| error.clone()),
        };
        for name in self.names.get(build).into_iter().flatten() {
            let source = path(dir, name);
            let rows = read_rows(&source)?;
            let verified = checked_counts(&source, Counts::actual(&rows))?;
            match existing.as_mut() {
                Some(snapshot) => {
                    if !snapshot.matches(&rows) {
                        return Err(format!(
                            "{number} 有不同的默认参数清单：{} 与 {}。已保留原记录，请核对两份来源",
                            snapshot.source(),
                            source.display()
                        ));
                    }
                    if let Snapshot::Local(_, _, already_verified) = snapshot {
                        *already_verified |= verified;
                    }
                }
                None => existing = Some(Snapshot::Local(source, rows, verified)),
            }
        }
        Ok(match existing {
            Some(snapshot) => Lookup::Existing(snapshot),
            None => Lookup::Vacant(path(dir, &number)),
        })
    }

    pub fn find(&self, build: &releases::Build) -> Result<Option<Snapshot>, String> {
        match self.lookup(build)? {
            Lookup::Existing(snapshot) => Ok(Some(snapshot)),
            Lookup::Vacant(_) => Ok(None),
        }
    }
}

fn local_numbers(dir: &Path) -> Result<Vec<String>, String> {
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
    let conflict =
        |source: &str| format!("{number} 已有不同的默认参数清单：{source}。已保留原记录");
    let (dest, action, verified) = match SnapshotIndex::scan(manager::plugin_data_dir())?
        .lookup(build)?
    {
        Lookup::Existing(snapshot) => {
            if !snapshot.matches(&rows) {
                return Err(conflict(&snapshot.source()));
            }
            match snapshot {
                Snapshot::Builtin(_) => return Ok(actual.receipt("已有相同清单", &number, true)),
                Snapshot::Local(path, _, verified) => (path, "已有相同清单", verified),
            }
        }
        Lookup::Vacant(dest) => {
            let action = if publish_csv(&dest, &rows)? {
                "已导入"
            } else if read_rows(&dest)? == rows {
                "已有相同清单"
            } else {
                return Err(conflict(&dest.to_string_lossy()));
            };
            let verified = checked_counts(&dest, actual)?;
            (dest, action, verified)
        }
    };
    // Publishing counts after the CSV makes a partial import safe to retry.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invalid_filename_only_blocks_lookup_of_the_complete_version_list() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let build = releases::parse("8.1.4.120").unwrap();
        fs::create_dir(dir.join("defaults")).unwrap();
        fs::write(path(dir, "invalid"), "").unwrap();
        fs::write(path(dir, &build.number()), "NAME,DEFAULT_VALUE\nA,1\n").unwrap();
        let snapshots = SnapshotIndex::scan(Ok(dir.to_owned())).unwrap();
        assert!(snapshots.find(&build).unwrap().is_some());
        assert!(
            snapshots
                .local_builds()
                .err()
                .unwrap()
                .contains("版本记录无效 \"invalid\"")
        );
    }

    #[test]
    fn missing_data_root_keeps_builtins_and_reports_the_original_error_for_other_versions() {
        let snapshots = SnapshotIndex::scan(Err("manager unavailable".into())).unwrap();
        let builtin = releases::parse(catalog::BASE_80).unwrap();
        assert!(matches!(
            snapshots.find(&builtin),
            Ok(Some(Snapshot::Builtin(_)))
        ));
        let local = releases::parse("8.1.4.120").unwrap();
        assert_eq!(snapshots.find(&local).err().unwrap(), "manager unavailable");
    }

    #[test]
    fn legacy_snapshots_share_verification_only_when_their_values_agree() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let first = "V8.1.4.120-Build(2026.10.12-99)ENT Pack1";
        let second = "V8.1.4.120-Build(2026.10.12-99)ENT Pack2";
        let build = releases::parse(first).unwrap();
        let canonical = path(dir, &build.number());
        let legacy = path(dir, second);
        let csv = "NAME,DEFAULT_VALUE\nA,01\nB,\n";
        fs::create_dir(dir.join("defaults")).unwrap();
        fs::write(path(dir, first), csv).unwrap();
        fs::write(&legacy, "NAME,DEFAULT_VALUE\nB,\nA,01\n").unwrap();
        fs::write(legacy.with_extension("counts"), "2,2,1\n").unwrap();
        let existing = || SnapshotIndex::scan(Ok(dir.to_owned()))?.find(&build);
        let snapshot = existing().unwrap().unwrap();
        assert!(snapshot.verified());
        assert_eq!(
            snapshot.entries().as_ref(),
            [("A", Some("01")), ("B", None)]
        );
        fs::write(&canonical, csv).unwrap();
        assert_eq!(
            existing().unwrap().unwrap().source(),
            canonical.to_string_lossy()
        );

        // A different value with identical statistics still conflicts.
        fs::write(&legacy, "NAME,DEFAULT_VALUE\nA,1\nB,\n").unwrap();
        let err = existing().err().unwrap();
        assert!(
            err.contains(&*canonical.to_string_lossy()) && err.contains(second),
            "{err}"
        );
        assert_eq!(fs::read_to_string(canonical).unwrap(), csv);
    }

    #[test]
    fn a_conflicting_legacy_snapshot_cannot_be_hidden_by_an_embedded_one() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let alternate = "V8.1.4.80-Build(2025.07.28-285229)ENT Pack25";
        let build = releases::parse(alternate).unwrap();
        assert!(matches!(
            SnapshotIndex::scan(Ok(dir.to_owned()))
                .unwrap()
                .find(&build),
            Ok(Some(Snapshot::Builtin(_)))
        ));
        fs::create_dir(dir.join("defaults")).unwrap();
        fs::write(path(dir, alternate), "NAME,DEFAULT_VALUE\nA,1\n").unwrap();
        let err = SnapshotIndex::scan(Ok(dir.to_owned()))
            .unwrap()
            .find(&build)
            .err()
            .unwrap();
        assert!(err.contains("不同") && err.contains(alternate), "{err}");
    }
}
