use super::{
    DEFAULT_HEADERS, Entry, Group, Instance, Writer, default_label, instance_header,
    instance_values, preview,
};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Priority {
    FileDiffers,
    TargetDiffers,
    Incomplete,
    Aligned,
}

pub(crate) struct Finding {
    pub(crate) priority: Priority,
    pub(crate) reason: String,
}

#[derive(Clone, Copy)]
pub(crate) enum CatalogValue<'a> {
    Absent,
    Unknown,
    Known(&'a str),
}

impl<'a> CatalogValue<'a> {
    fn lookup(entries: &[Entry<'a>], name: &str) -> Self {
        match entries.binary_search_by_key(&name, |entry| entry.0) {
            Ok(i) => entries[i].1.map_or(Self::Unknown, Self::Known),
            Err(_) => Self::Absent,
        }
    }

    pub(crate) fn value(self) -> Option<&'a str> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown | Self::Absent => None,
        }
    }

    fn label(self) -> &'a str {
        match self {
            Self::Absent => "清单无此项",
            value => default_label(value.value()),
        }
    }
}

impl Finding {
    fn new(run: Option<&str>, file: Option<&str>, target: CatalogValue<'_>) -> Self {
        let mut reasons = Vec::new();
        let mut priority = Priority::Incomplete;
        if run.zip(file).is_some_and(|(a, b)| a != b) {
            reasons.push("运行值与文件值不同");
            priority = Priority::FileDiffers;
        }
        if run.zip(target.value()).is_some_and(|(a, b)| a != b) {
            reasons.push("运行值与目标默认值不同");
            priority = priority.min(Priority::TargetDiffers);
        }
        if run.is_none() {
            reasons.push("缺少运行值");
        }
        if file.is_none() {
            reasons.push("缺少文件值");
        }
        match target {
            CatalogValue::Absent => reasons.push("目标清单无此项"),
            CatalogValue::Unknown => reasons.push("目标默认值待核实"),
            CatalogValue::Known(_) => {}
        }
        if reasons.is_empty() {
            priority = Priority::Aligned;
            reasons.push("运行值、文件值均与目标默认值一致");
        }
        Self {
            priority,
            reason: reasons.join("，"),
        }
    }
}

pub(crate) struct InstanceRow<'a> {
    pub fields: &'a [String],
    pub run: Option<&'a str>,
    pub file: Option<&'a str>,
    before: CatalogValue<'a>,
    pub target: CatalogValue<'a>,
    pub finding: Finding,
}

pub(crate) struct InstanceReview<'a> {
    pub columns: &'a [String],
    pub rows: BTreeMap<&'a str, InstanceRow<'a>>,
}

impl<'a> InstanceReview<'a> {
    pub(super) fn new(data: &'a Instance, low: Option<&[Entry<'a>]>, high: &[Entry<'a>]) -> Self {
        let rows = data
            .rows
            .iter()
            .map(|(name, fields)| {
                let run = data.value(fields, "PARA_VALUE");
                let file = data.value(fields, "FILE_VALUE");
                let before = low.map_or(CatalogValue::Unknown, |entries| {
                    CatalogValue::lookup(entries, name)
                });
                let target = CatalogValue::lookup(high, name);
                let finding = Finding::new(run, file, target);
                (
                    name.as_str(),
                    InstanceRow {
                        fields,
                        run,
                        file,
                        before,
                        target,
                        finding,
                    },
                )
            })
            .collect();
        Self {
            columns: &data.columns,
            rows,
        }
    }

    pub(super) fn write(&self, out: Option<&mut impl Writer>) -> String {
        let mut rows: Vec<_> = self.rows.iter().collect();
        rows.sort_by_key(|(_, row)| row.finding.priority);
        let split = rows.partition_point(|(_, row)| row.finding.priority != Priority::Aligned);
        let mut summary = format!(
            "实例关注 {split} 项，运行值和文件值均与目标默认值一致 {} 项。",
            rows.len() - split
        );
        for (name, row) in rows.iter().take(split.min(3)) {
            write!(summary, "\n  {}  {}", preview(name), row.finding.reason).unwrap();
        }
        let Some(out) = out else { return summary };
        for (group, title, batch) in [
            (Group::Instance, "实例 CSV 对照 · 关注项", &rows[..split]),
            (Group::Aligned, "实例 CSV 对照 · 与目标一致", &rows[split..]),
        ] {
            if batch.is_empty() {
                continue;
            }
            let aligned = matches!(group, Group::Aligned);
            if aligned {
                out.begin_fold(batch.len());
            }
            out.section(group, title, batch.len());
            instance_header(
                out,
                &DEFAULT_HEADERS[..1],
                self.columns,
                &["低版本默认值", "高版本默认值", "判断依据"],
            );
            for &(&name, row) in batch {
                out.row(
                    std::iter::once(name)
                        .chain(instance_values(row.fields))
                        .chain([row.before.label(), row.target.label(), &row.finding.reason]),
                );
            }
            out.end();
            if aligned {
                out.end_fold();
            }
        }
        summary
    }
}
