use super::{
    DEFAULT_HEADERS, Entry, Group, Instance, Writer, default_label, instance_header,
    instance_values, preview,
};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    FileDiffers,
    TargetDiffers,
    Incomplete,
    Aligned,
}

pub(super) struct Finding {
    priority: Priority,
    pub(super) reason: String,
}

impl Finding {
    fn new(run: Option<&str>, file: Option<&str>, target: Option<Option<&str>>) -> Self {
        let mut reasons = Vec::new();
        let mut priority = Priority::Incomplete;
        let target_value = target.flatten();
        if run.zip(file).is_some_and(|(a, b)| a != b) {
            reasons.push("运行值与文件值不同");
            priority = Priority::FileDiffers;
        }
        if run.zip(target_value).is_some_and(|(a, b)| a != b) {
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
            None => reasons.push("目标清单无此项"),
            Some(None) => reasons.push("目标默认值待核实"),
            Some(Some(_)) => {}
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

fn lookup<'a>(entries: &[Entry<'a>], name: &str) -> Option<Option<&'a str>> {
    entries
        .binary_search_by_key(&name, |e| e.0)
        .ok()
        .map(|i| entries[i].1)
}

pub(super) fn assess(data: &Instance, fields: &[String], target: Option<Option<&str>>) -> Finding {
    let value = |column| {
        data.columns
            .iter()
            .position(|s| s.trim().eq_ignore_ascii_case(column))
            .map(|i| fields[i].as_str())
            .filter(|s| !s.is_empty())
    };
    Finding::new(value("PARA_VALUE"), value("FILE_VALUE"), target)
}

pub(super) fn review(
    out: &mut impl Writer,
    data: &Instance,
    low: Option<&[Entry<'_>]>,
    high: &[Entry<'_>],
) -> String {
    let mut rows = Vec::with_capacity(data.rows.len());
    for (name, fields) in &data.rows {
        let target = lookup(high, name);
        let finding = assess(data, fields, target);
        let before = low.map_or("待核实", |entries| {
            lookup(entries, name).map_or("清单无此项", default_label)
        });
        let after = target.map_or("清单无此项", default_label);
        rows.push((finding, name, fields, before, after));
    }
    rows.sort_by_key(|r| r.0.priority);
    let split = rows.partition_point(|r| r.0.priority != Priority::Aligned);
    let mut summary = format!(
        "实例关注 {split} 项，运行值和文件值均与目标默认值一致 {} 项。",
        rows.len() - split
    );
    for (finding, name, ..) in rows.iter().take(split.min(3)) {
        write!(summary, "\n  {}  {}", preview(name), finding.reason).unwrap();
    }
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
            &data.columns,
            &["低版本默认值", "高版本默认值", "判断依据"],
        );
        for (finding, name, fields, before, after) in batch {
            out.row(
                std::iter::once(name.as_str())
                    .chain(instance_values(fields))
                    .chain([*before, *after, &finding.reason]),
            );
        }
        out.end();
        if aligned {
            out.end_fold();
        }
    }
    summary
}
