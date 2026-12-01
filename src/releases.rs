use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const HISTORY: &str = "manual-versions.txt";
const FORMAT: &str = "需要完整达梦构建号，例如 V8.1.4.116-Build(2025.09.09-292243)ENT Pack6";

#[derive(Debug, Ord, PartialOrd, Eq, PartialEq)]
pub struct Build {
    edition: String,
    version: [u32; 4],
    date: NaiveDate,
    revision: u64,
    pack: Option<u32>,
}

impl Build {
    pub fn number(&self) -> String {
        let [a, b, c, d] = self.version;
        let pack = self.pack.map(|p| format!(" Pack{p}")).unwrap_or_default();
        format!(
            "V{a}.{b}.{c}.{d}-Build({}-{}){}{pack}",
            self.date.format("%Y.%m.%d"),
            self.revision,
            self.edition
        )
    }
}

pub fn parse(raw: &str) -> Result<Build, String> {
    let text = raw.trim().to_ascii_uppercase();
    if text.chars().any(char::is_control) {
        return Err(FORMAT.into());
    }
    let (version, tail) = text
        .strip_prefix('V')
        .and_then(|v| v.split_once("-BUILD("))
        .ok_or(FORMAT)?;
    let (build, suffix) = tail.split_once(')').ok_or(FORMAT)?;
    let (date, revision) = build.split_once('-').ok_or(FORMAT)?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = version.split('.');
    let mut version = [0; 4];
    for part in &mut version {
        *part = parts
            .next()
            .filter(|s| digits(s))
            .and_then(|s| s.parse().ok())
            .ok_or(FORMAT)?;
    }
    if parts.next().is_some() || !digits(revision) {
        return Err(FORMAT.into());
    }
    let date = NaiveDate::parse_from_str(date, "%Y.%m.%d").map_err(|_| FORMAT)?;
    let mut suffix = suffix.split_whitespace();
    let edition = suffix
        .next()
        .filter(|s| s.bytes().all(|b| b.is_ascii_alphabetic()))
        .ok_or(FORMAT)?;
    let pack = suffix
        .next()
        .map(|field| {
            field
                .strip_prefix("PACK")
                .filter(|s| digits(s))
                .and_then(|s| s.parse().ok())
                .ok_or(FORMAT)
        })
        .transpose()?;
    if suffix.next().is_some() {
        return Err(FORMAT.into());
    }
    Ok(Build {
        edition: edition.to_owned(),
        version,
        date,
        revision: revision.parse().map_err(|_| FORMAT)?,
        pack,
    })
}

fn read_history(dir: &Path) -> io::Result<String> {
    match fs::read_to_string(dir.join(HISTORY)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn known<'a>(history: &'a str, imported: &'a [String]) -> Result<BTreeMap<Build, &'a str>, String> {
    let mut known = BTreeMap::new();
    for number in crate::catalog::CATALOGS
        .iter()
        .map(|c| c.number)
        .chain(history.lines())
        .chain(imported.iter().map(String::as_str))
    {
        let key = parse(number).map_err(|err| format!("版本记录无效 {number:?}：{err}"))?;
        known.entry(key).or_insert(number);
    }
    Ok(known)
}

pub fn list(dir: &Path, details: bool) -> Result<String, String> {
    let history =
        read_history(dir).map_err(|e| format!("读取 {} 失败：{e}", dir.join(HISTORY).display()))?;
    let mut list = String::new();
    if details {
        list.push_str("完整构建号\t清单状态\t参数数\t平台\t完整性\n");
    }
    for (build, number) in known(&history, &crate::defaults::local_numbers(dir)?)? {
        list.push_str(number);
        if details {
            use crate::defaults::{self, Snapshot};
            use std::fmt::Write;
            if let Ok(c) = crate::catalog::find(&build.number()) {
                write!(
                    list,
                    "\t内置清单\t{}\t{}\t{}",
                    c.defaults.len(),
                    c.platform,
                    defaults::CHECKED
                )
                .unwrap();
            } else if let Some(Snapshot::Local(_, rows, verified)) = defaults::local(dir, &build)? {
                write!(
                    list,
                    "\t已导入\t{}\t—\t{}",
                    rows.len(),
                    if verified {
                        defaults::CHECKED
                    } else {
                        defaults::UNVERIFIED
                    }
                )
                .unwrap();
            } else {
                list.push_str("\t仅登记 · 缺清单\t—\t—\t—");
            }
        }
        list.push('\n');
    }
    Ok(list)
}

pub fn record(dir: &Path, build: Build, number: &str) -> Result<String, String> {
    let failure = |e: io::Error| format!("登记版本失败（{}）：{e}", dir.display());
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
    let imported = crate::defaults::local_numbers(dir)?;
    let known = known(&history, &imported)?;
    if let Some(existing) = known.get(&build) {
        return Ok(format!("已知构建（重复）：{existing}\n"));
    }
    let previous = known
        .iter()
        .rev()
        .find(|(key, _)| key.edition == build.edition);
    let message = match previous {
        None => format!("首次登记 {} 构建：{number}\n", build.edition),
        Some((latest, previous)) if &build > latest => format!("新版：{previous} → {number}\n"),
        Some((_, latest)) => format!("补录旧版：{number}（当前最高：{latest}）\n"),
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
