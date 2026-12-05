pub(crate) mod comparison;
pub(crate) mod instance;
mod markdown;
pub(crate) mod snapshots;
#[cfg(test)]
mod tests;

use crate::checklist::Checklist;
use crate::input::Instance;
use comparison::{CatalogDiff, Change};
use instance::InstanceReview;
use std::fmt::Write;

type Entry<'a> = (&'a str, Option<&'a str>);

pub struct Version<'a> {
    pub number: &'a str,
    pub source: &'a str,
    pub verified: bool,
    pub defaults: &'a [Entry<'a>],
}

pub struct InstanceExport<'a> {
    pub label: &'static str,
    pub version: &'a str,
    pub source: &'a str,
    pub data: &'a Instance,
}

pub(super) enum Group {
    Tasks,
    Changed,
    Added,
    Removed,
    Unknown,
    Sources,
    Instance,
    Aligned,
}

pub(super) trait Writer {
    fn begin_fold(&mut self, rows: usize);
    fn end_fold(&mut self);
    fn notice(&mut self, message: &str);
    fn summary(&mut self, message: &str, counts: Option<[usize; 4]>);
    fn section(&mut self, group: Group, title: &str, rows: usize);
    fn header<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>);
    fn row<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>);
    fn end(&mut self);
}

fn section<'a, const N: usize>(
    out: &mut impl Writer,
    group: Group,
    title: &str,
    headers: [&str; N],
    rows: impl ExactSizeIterator<Item = [&'a str; N]>,
) {
    let count = rows.len();
    out.section(group, title, count);
    if count > 0 {
        out.header(headers);
        for fields in rows {
            out.row(fields);
        }
        out.end();
    }
}

fn write_sources(out: &mut impl Writer, sources: &[[&str; 3]]) {
    section(
        out,
        Group::Sources,
        "版本与来源",
        ["数据", "基线版本号", "来源"],
        sources.iter().copied(),
    );
}

pub(crate) fn default_label(value: Option<&str>) -> &str {
    match value {
        None => "待核实",
        Some("") => "（空字符串）",
        Some(text) => text,
    }
}

const DEFAULT_HEADERS: [&str; 3] = ["参数名", "低版本默认值", "高版本默认值"];

fn instance_header(out: &mut impl Writer, before: &[&str], columns: &[String], after: &[&str]) {
    let columns: Vec<_> = columns
        .iter()
        .map(|name| format!("实例 CSV · {name}"))
        .collect();
    out.header(
        before
            .iter()
            .copied()
            .chain(columns.iter().map(String::as_str))
            .chain(after.iter().copied()),
    );
}

fn instance_values(fields: &[String]) -> impl Iterator<Item = &str> {
    fields.iter().map(|field| {
        if field.is_empty() {
            "（空字段）"
        } else {
            field.as_str()
        }
    })
}

fn write_changes(out: &mut impl Writer, changed: &[Change<'_>], instance: Option<&InstanceReview>) {
    out.section(Group::Changed, "默认值不同", changed.len());
    if changed.is_empty() {
        return;
    }
    if let Some(instance) = instance {
        instance_header(out, &DEFAULT_HEADERS, instance.columns, &["实例判断"]);
    } else {
        out.header(DEFAULT_HEADERS);
    }
    for change in changed {
        let defaults = [
            change.name,
            default_label(Some(change.before)),
            default_label(Some(change.after)),
        ];
        let Some(instance) = instance else {
            out.row(defaults);
            continue;
        };
        if let Some(row) = instance.rows.get(change.name) {
            out.row(
                defaults
                    .into_iter()
                    .chain(instance_values(row.fields))
                    .chain([row.finding.reason.as_str()]),
            );
        } else {
            let missing = std::iter::once("实例未导出此参数")
                .chain(std::iter::repeat(""))
                .take(instance.columns.len());
            out.row(defaults.into_iter().chain(missing).chain(["待补采"]));
        }
    }
    out.end();
}

// Keep imported values on a single terminal line, including CSV control characters.
pub(crate) fn preview(value: &str) -> String {
    let mut chars = value.chars();
    let mut text: String = chars
        .by_ref()
        .take(48)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

fn write_catalog_details(out: &mut impl Writer, diff: &CatalogDiff<'_>) {
    for (group, title, column, rows, notice) in [
        (
            Group::Added,
            "仅目标清单有",
            "高版本默认值",
            &diff.added,
            "仅目标清单有：结合目标构建说明，核对新增配置是否适用于本实例。",
        ),
        (
            Group::Removed,
            "仅源清单有",
            "低版本默认值",
            &diff.removed,
            "仅源清单有：先核对两侧采集完整性，再查目标构建说明，确认是否改名或废弃。",
        ),
    ] {
        section(
            out,
            group,
            title,
            ["参数名", column],
            rows.iter()
                .map(|&(name, value)| [name, default_label(value)]),
        );
        if !rows.is_empty() {
            out.notice(notice);
        }
    }
    if diff.missing_one.is_empty() && diff.missing_both.is_empty() {
        out.section(Group::Unknown, "默认值待核实", 0);
    }
    if !diff.missing_one.is_empty() {
        section(
            out,
            Group::Unknown,
            "默认值待核实 · 单侧缺值",
            DEFAULT_HEADERS,
            diff.missing_one
                .iter()
                .map(|&(name, before, after)| [name, default_label(before), default_label(after)]),
        );
    }
    if !diff.missing_both.is_empty() {
        section(
            out,
            Group::Unknown,
            "默认值待核实 · 两侧缺值",
            ["参数名"],
            diff.missing_both.iter().map(|&name| [name]),
        );
    }
}

fn write_comparison(
    mut out: Option<&mut impl Writer>,
    diff: &CatalogDiff<'_>,
    sources: &[[&str; 3]],
    instance: Option<&InstanceReview>,
    checklist: &Checklist,
) -> String {
    let unknown_detail = match (diff.missing_one.len(), diff.missing_both.len()) {
        (0, 0) => String::new(),
        (0, _) => "，全部为两侧缺值".into(),
        (_, 0) => "，全部为单侧缺值".into(),
        (one, both) => format!("，其中单侧缺值 {one} 项，两侧缺值 {both} 项"),
    };
    let counts = [
        diff.changed.len(),
        diff.added.len(),
        diff.removed.len(),
        diff.missing_one.len() + diff.missing_both.len(),
    ];
    let [changes, additions, removals, unknowns] = counts;
    let summary = format!(
        "默认值变化 {changes} 项，仅目标清单有 {additions} 项，仅源清单有 {removals} 项，默认值待核实 {unknowns} 项{unknown_detail}。"
    );
    if let Some(out) = out.as_deref_mut() {
        out.summary(&summary, Some(counts));
    }
    let tasks = checklist.show(out.as_deref_mut(), instance.is_some());
    if let Some(out) = out.as_deref_mut() {
        write_changes(out, &diff.changed, instance);
        write_sources(out, sources);
    }
    let instance_summary = instance.map(|data| data.write(out.as_deref_mut()));
    if let Some(out) = out {
        write_catalog_details(out, diff);
    }
    let mut terminal = format!("{tasks}\n{summary}");
    for change in diff.changed.iter().take(5) {
        write!(
            terminal,
            "\n  {}  {} → {}",
            preview(change.name),
            preview(default_label(Some(change.before))),
            preview(default_label(Some(change.after)))
        )
        .unwrap();
        if let Some(data) = instance {
            let reason = data
                .rows
                .get(change.name)
                .map_or("实例未导出此参数", |row| {
                    row.finding.reason.as_str()
                });
            write!(terminal, " {reason}。").unwrap();
        }
    }
    if changes > 5 {
        write!(terminal, "\n  另有 {} 项，见完整报告。", changes - 5).unwrap();
    }
    if let Some(instance_summary) = instance_summary {
        write!(terminal, "\n{instance_summary}").unwrap();
    }
    terminal
}

pub enum Format {
    Summary,
    Markdown,
    Html,
}

pub struct RenderedReview {
    pub report: Option<String>,
    pub summary: String,
    pub checklist: Checklist,
}

pub fn render(
    low: Option<Version<'_>>,
    high: Version<'_>,
    instance: Option<InstanceExport<'_>>,
    format: Format,
) -> RenderedReview {
    let source = low
        .as_ref()
        .map(|v| v.number)
        .or_else(|| instance.as_ref().map(|v| v.version))
        .unwrap_or("待核实");
    let (report, summary, checklist) = match format {
        Format::Html => {
            let mut page = crate::html::Page::new(
                source,
                high.number,
                instance.as_ref().map(|export| export.data),
            );
            let (summary, checklist) = write_review(Some(&mut page), source, low, high, instance);
            (Some(page.finish()), summary, checklist)
        }
        Format::Summary | Format::Markdown => {
            let mut text = matches!(format, Format::Markdown)
                .then(|| String::from("# 达梦数据库升级参数评审\n"));
            let (summary, checklist) = write_review(text.as_mut(), source, low, high, instance);
            (text, summary, checklist)
        }
    };
    RenderedReview {
        report,
        summary,
        checklist,
    }
}

fn write_review(
    mut out: Option<&mut impl Writer>,
    source_number: &str,
    low: Option<Version<'_>>,
    high: Version<'_>,
    instance: Option<InstanceExport<'_>>,
) -> (String, Checklist) {
    let diff = low
        .as_ref()
        .map(|low| CatalogDiff::between(low.defaults, high.defaults));
    let assessed = instance.as_ref().map(|export| {
        InstanceReview::new(
            export.data,
            low.as_ref().map(|low| low.defaults),
            high.defaults,
        )
    });
    let checklist = Checklist::build(
        source_number,
        high.number,
        diff.as_ref().map_or(&[], |diff| diff.changed.as_slice()),
        assessed.as_ref(),
    );
    let mut terminal = format!("{source_number} → {}\n", high.number);
    for (label, version) in [("源", low.as_ref()), ("目标", Some(&high))] {
        if let Some(version) = version
            && !version.verified
        {
            let notice = format!(
                "{label}清单（{} 项）：{}。单侧缺项可能来自漏导。",
                version.defaults.len(),
                crate::defaults::UNVERIFIED
            );
            if let Some(out) = out.as_deref_mut() {
                out.notice(&notice);
            }
            writeln!(terminal, "{notice}").unwrap();
        }
    }
    let mut sources = Vec::with_capacity(3);
    if let Some(low) = &low {
        sources.push(["低版本默认参数清单", low.number, low.source]);
    }
    sources.push(["高版本默认参数清单", high.number, high.source]);
    if let Some(export) = &instance {
        sources.push([export.label, export.version, export.source]);
    }
    let summary = if let Some(diff) = &diff {
        write_comparison(out, diff, &sources, assessed.as_ref(), &checklist)
    } else {
        let message = "源构建缺少默认参数清单，本次仅提供实例对照。";
        if let Some(out) = out.as_deref_mut() {
            out.summary(message, None);
            write_sources(out, &sources);
        }
        let mut summary = format!(
            "{}\n{message}",
            checklist.show(out.as_deref_mut(), instance.is_some())
        );
        if let Some(assessed) = assessed {
            write!(summary, "\n{}", assessed.write(out)).unwrap();
        }
        summary
    };

    terminal.push_str(&summary);
    (terminal, checklist)
}
