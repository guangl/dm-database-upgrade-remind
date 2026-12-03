use crate::defaults::SnapshotIndex;
use chrono::NaiveDate;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const HISTORY: &str = "manual-versions.txt";
const FORMAT: &str = "需要四段达梦基线版本号，例如 8.1.4.116";

#[derive(Clone, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub struct Build([u32; 4]);

impl Build {
    pub fn number(&self) -> String {
        let [a, b, c, d] = self.0;
        format!("{a}.{b}.{c}.{d}")
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn version_parts(text: &str) -> Option<[u32; 4]> {
    let mut parts = text.split('.');
    let mut version = [0; 4];
    for part in &mut version {
        *part = parts.next().filter(|s| digits(s))?.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

pub fn parse(raw: &str) -> Result<Build, String> {
    let text = raw.trim().to_ascii_uppercase();
    if text.chars().any(char::is_control) {
        return Err(FORMAT.into());
    }
    let bare = text.strip_prefix('V').unwrap_or(&text);
    if let Some(version) = version_parts(bare) {
        return Ok(Build(version));
    }

    // Previous releases stored the complete vendor build in history, bundles
    // and filenames. Validate that format before extracting its baseline.
    let (version, tail) = text
        .strip_prefix('V')
        .and_then(|v| v.split_once("-BUILD("))
        .ok_or(FORMAT)?;
    let version = version_parts(version).ok_or(FORMAT)?;
    let (build, suffix) = tail.split_once(')').ok_or(FORMAT)?;
    let (date, revision) = build.split_once('-').ok_or(FORMAT)?;
    NaiveDate::parse_from_str(date, "%Y.%m.%d").map_err(|_| FORMAT)?;
    if !digits(revision) || revision.parse::<u64>().is_err() {
        return Err(FORMAT.into());
    }
    let mut fields = suffix.split_whitespace();
    if !fields
        .next()
        .is_some_and(|edition| edition.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        return Err(FORMAT.into());
    }
    if let Some(field) = fields.next() {
        let pack = field.strip_prefix("PACK").ok_or(FORMAT)?;
        if !digits(pack) || pack.parse::<u32>().is_err() || fields.next().is_some() {
            return Err(FORMAT.into());
        }
    }
    Ok(Build(version))
}

fn read_history(dir: &Path) -> io::Result<String> {
    match fs::read_to_string(dir.join(HISTORY)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn known(dir: &Path, history: &str) -> Result<(BTreeSet<Build>, SnapshotIndex), String> {
    let snapshots = SnapshotIndex::scan(Ok(dir.to_owned()))?;
    let mut known = BTreeSet::new();
    for number in crate::catalog::CATALOGS
        .iter()
        .map(|c| c.number)
        .chain(history.lines())
    {
        let key = parse(number).map_err(|err| format!("版本记录无效 {number:?}：{err}"))?;
        known.insert(key);
    }
    known.extend(snapshots.local_builds()?.cloned());
    Ok((known, snapshots))
}

fn read_known(dir: &Path) -> Result<(BTreeSet<Build>, SnapshotIndex), String> {
    let history = read_history(dir).map_err(|e| {
        format!(
            "读取 {} 失败：{}",
            dir.join(HISTORY).display(),
            crate::diagnostic::io_error(&e)
        )
    })?;
    known(dir, &history)
}

pub fn known_numbers(dir: &Path) -> Result<impl Iterator<Item = String> + use<>, String> {
    let (known, _) = read_known(dir)?;
    Ok(known.into_iter().map(|build| build.number()))
}

pub fn resolve_pair(low: &str, high: &str) -> Result<(Build, Build), crate::Failure> {
    let resolve = |label: &str, raw: &str| {
        parse(raw).map_err(|err| crate::Failure::Usage(format!("{label} {raw:?} 无效：{err}")))
    };
    Ok((resolve("源版本号", low)?, resolve("目标版本号", high)?))
}

pub fn list(dir: &Path, details: bool) -> Result<String, String> {
    let mut list = String::new();
    if details {
        list.push_str("基线版本号\t清单状态\t参数数\t平台\t完整性\t操作\n");
    }
    let (known, snapshots) = read_known(dir)?;
    for build in known {
        list.push_str(&build.number());
        if details {
            use crate::defaults::{self, Snapshot};
            use std::fmt::Write;
            if let Some(snapshot) = snapshots.find(&build)? {
                let (kind, count, platform) = match &snapshot {
                    Snapshot::Builtin(catalog) => {
                        ("内置清单", catalog.defaults.len(), catalog.platform)
                    }
                    Snapshot::Local(_, rows, _) => ("已导入", rows.len(), "—"),
                };
                write!(
                    list,
                    "\t{kind}\t{count}\t{platform}\t{}\t可比较",
                    defaults::verification_label(snapshot.verified())
                )
                .unwrap();
            } else {
                write!(
                    list,
                    "\t仅登记 · 缺清单\t—\t—\t—\tdm-database-upgrade-remind import '{}' defaults.csv",
                    build.number()
                )
                .unwrap();
            }
        }
        list.push('\n');
    }
    Ok(list)
}

pub fn record(dir: &Path, build: Build) -> Result<String, String> {
    let failure = |e: io::Error| {
        format!(
            "登记版本失败（{}）：{}",
            dir.display(),
            crate::diagnostic::io_error(&e)
        )
    };
    fs::create_dir_all(dir).map_err(failure)?;
    // The lock file keeps its identity when the history is atomically replaced.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("manual-versions.lock"))
        .map_err(failure)?;
    lock.lock().map_err(failure)?;
    let history = read_history(dir).map_err(failure)?;
    let (known, _) = known(dir, &history)?;
    let number = build.number();
    if known.contains(&build) {
        return Ok(format!("已知版本（重复）：{number}\n"));
    }
    let message = match known.last() {
        None => format!("首次登记基线版本：{number}\n"),
        Some(previous) if &build > previous => format!("新版：{} → {number}\n", previous.number()),
        Some(latest) => format!("补录旧版：{number}（当前最高：{}）\n", latest.number()),
    };
    let mut file = NamedTempFile::new_in(dir).map_err(failure)?;
    file.write_all(history.as_bytes()).map_err(failure)?;
    if !history.is_empty() && !history.ends_with('\n') {
        writeln!(file).map_err(failure)?;
    }
    writeln!(file, "{number}").map_err(failure)?;
    file.as_file().sync_all().map_err(failure)?;
    file.persist(dir.join(HISTORY))
        .map_err(|e| failure(e.error))?;
    Ok(message)
}
