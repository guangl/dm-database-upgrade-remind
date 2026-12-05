use crate::input;
use std::collections::BTreeMap;
use std::io::{Read, Write};

pub(super) type Rows = BTreeMap<String, Option<String>>;

pub(super) fn read(reader: impl Read, require_null_flag: bool) -> Result<Rows, String> {
    let data = input::instance(reader)?;
    let columns: Vec<_> = data
        .columns
        .iter()
        .map(|name| name.trim().to_ascii_uppercase())
        .collect();
    let with_null_flag = columns == ["DEFAULT_VALUE", "IS_NULL"];
    if require_null_flag && !with_null_flag {
        return Err("采集文件需要 NAME、DEFAULT_VALUE、IS_NULL 三列".into());
    }
    if !with_null_flag && columns != ["DEFAULT_VALUE"] {
        return Err("默认参数 CSV 需要 NAME（或 PARA_NAME）和 DEFAULT_VALUE 两列".into());
    }
    data.rows
        .into_iter()
        .map(|(name, fields)| {
            if !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!("无效的参数名 {name:?}"));
            }
            let mut fields = fields.into_iter();
            let text = fields.next().expect("validated DEFAULT_VALUE column");
            let value = match fields.next().as_deref() {
                Some("0") => Some(text),
                Some("1") if text.is_empty() => None,
                None => (!text.is_empty()).then_some(text),
                _ => {
                    return Err(format!(
                        "{name} 的 IS_NULL 必须为 0 或 1，且为 1 时默认值必须为空"
                    ));
                }
            };
            Ok((name, value))
        })
        .collect()
}

pub(super) fn write(csv: &mut csv::Writer<impl Write>, rows: &Rows) -> Result<(), csv::Error> {
    // Legacy two-column snapshots already distinguish every value except an explicit empty string.
    let with_null_flag = rows.values().any(|v| v.as_deref() == Some(""));
    let header = ["NAME", "DEFAULT_VALUE", "IS_NULL"];
    let width = if with_null_flag { 3 } else { 2 };
    csv.write_record(&header[..width])?;
    for (name, value) in rows {
        let flag = if value.is_none() { "1" } else { "0" };
        let row = [name, value.as_deref().unwrap_or(""), flag];
        csv.write_record(&row[..width])?;
    }
    Ok(())
}

/// Source query counts in the order COUNT(*), COUNT(DISTINCT PARA_NAME), NULL defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub(super) total: usize,
    pub(super) unique: usize,
    pub(super) nulls: usize,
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
    pub(super) fn actual(rows: &Rows) -> Self {
        // Parsing rejects duplicate parameter names before constructing Rows.
        Self {
            total: rows.len(),
            unique: rows.len(),
            nulls: rows.values().filter(|v| v.is_none()).count(),
        }
    }

    pub(super) fn check(self, actual: Self) -> Result<(), String> {
        if self != actual {
            return Err(format!(
                "采集统计不匹配（总数,唯一参数名数,NULL数）：源库 {self}，CSV {actual}"
            ));
        }
        Ok(())
    }
}
