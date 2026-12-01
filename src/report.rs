pub(crate) mod instance;
use crate::checklist::Checklist;

use std::cmp::Ordering;
use std::fmt::Write;

use crate::input::Instance;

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

// Escape data before inserting it into a GitHub-flavored Markdown table.
// Line breaks stay in the original cell, including those from quoted CSV fields.
fn append_cell(escaped: &mut String, value: &str) {
    let mut chars = value.chars().peekable();
    let mut previous = None;
    while let Some(ch) = chars.next() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '|' => escaped.push_str("&#124;"),
            // Markdown trims edge spaces and collapses adjacent whitespace.
            ' ' if previous.is_none()
                || chars.peek().is_none()
                || previous == Some(' ')
                || chars.peek() == Some(&' ') =>
            {
                escaped.push_str("&nbsp;");
            }
            '\t' => escaped.push_str("&#x2409;"),
            '\r' | '\n' => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                escaped.push_str("<br>");
            }
            '_' if previous.is_some_and(char::is_alphanumeric)
                && chars.peek().is_some_and(|c| c.is_alphanumeric()) =>
            {
                escaped.push('_');
            }
            '\\' | '`' | '*' | '_' | '[' | ']' | '~' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
        previous = Some(ch);
    }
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

impl Writer for String {
    fn begin_fold(&mut self, rows: usize) {
        writeln!(
            self,
            "\n<details><summary>与目标一致（{rows} 项）</summary>\n"
        )
        .unwrap();
    }

    fn end_fold(&mut self) {
        self.push_str("\n</details>\n");
    }

    fn notice(&mut self, message: &str) {
        writeln!(self, "\n> {message}").unwrap();
    }

    fn summary(&mut self, message: &str, _: Option<[usize; 4]>) {
        writeln!(self, "\n## 评审摘要\n\n{message}").unwrap();
    }

    fn section(&mut self, _: Group, title: &str, rows: usize) {
        writeln!(self, "\n## {title}\n").unwrap();
        if rows == 0 {
            self.push_str("无。\n");
        }
    }

    fn header<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>) {
        let fields: Vec<_> = fields.into_iter().collect();
        self.row(fields.iter().copied());
        writeln!(self, "|{}", " --- |".repeat(fields.len())).unwrap();
    }

    fn row<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>) {
        for field in fields {
            self.push_str("| ");
            append_cell(self, field);
            self.push(' ');
        }
        self.push_str("|\n");
    }

    fn end(&mut self) {}
}

fn section<const N: usize>(
    out: &mut impl Writer,
    group: Group,
    title: &str,
    headers: [&str; N],
    rows: &[[&str; N]],
) {
    out.section(group, title, rows.len());
    if !rows.is_empty() {
        out.header(headers);
        for fields in rows {
            out.row(*fields);
        }
        out.end();
    }
}

fn write_sources(out: &mut impl Writer, sources: &[[&str; 3]]) {
    section(
        out,
        Group::Sources,
        "版本与来源",
        ["数据", "完整版本号", "来源"],
        sources,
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

fn write_changes(out: &mut impl Writer, changed: &[[&str; 3]], instance: Option<&Instance>) {
    let Some(instance) = instance.filter(|_| !changed.is_empty()) else {
        out.section(Group::Changed, "默认值不同", changed.len());
        if !changed.is_empty() {
            out.header(DEFAULT_HEADERS);
            for &[name, before, after] in changed {
                out.row([
                    name,
                    default_label(Some(before)),
                    default_label(Some(after)),
                ]);
            }
            out.end();
        }
        return;
    };
    out.section(Group::Changed, "默认值不同", changed.len());
    instance_header(out, &DEFAULT_HEADERS, &instance.columns, &["实例判断"]);
    for &row in changed {
        let defaults = [
            row[0],
            default_label(Some(row[1])),
            default_label(Some(row[2])),
        ]
        .into_iter();
        if let Some(fields) = instance.rows.get(row[0]) {
            let finding = instance::assess(instance, fields, Some(Some(row[2])));
            out.row(
                defaults
                    .chain(instance_values(fields))
                    .chain([finding.reason.as_str()]),
            );
        } else {
            let missing = std::iter::once("实例未导出此参数")
                .chain(std::iter::repeat(""))
                .take(instance.columns.len());
            out.row(defaults.chain(missing).chain(["待补采"]));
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

fn compare(
    out: &mut impl Writer,
    low_catalog: &[Entry<'_>],
    high_catalog: &[Entry<'_>],
    sources: &[[&str; 3]],
    instance: Option<&Instance>,
    checklist: &Checklist,
) -> String {
    let (mut low, mut high) = (low_catalog, high_catalog);
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    let mut missing_one = Vec::new();
    let mut missing_both = Vec::new();

    while let (Some((&(a, before), low_tail)), Some((&(b, after), high_tail))) =
        (low.split_first(), high.split_first())
    {
        match a.cmp(b) {
            Ordering::Less => {
                removed.push([a, default_label(before)]);
                low = low_tail;
            }
            Ordering::Greater => {
                added.push([b, default_label(after)]);
                high = high_tail;
            }
            Ordering::Equal => {
                match (before, after) {
                    (Some(old), Some(new)) if old != new => changed.push([a, old, new]),
                    (Some(_), Some(_)) => {}
                    (None, Some(_)) | (Some(_), None) => {
                        missing_one.push([a, default_label(before), default_label(after)]);
                    }
                    (None, None) => missing_both.push([a]),
                }
                low = low_tail;
                high = high_tail;
            }
        }
    }
    removed.extend(
        low.iter()
            .map(|&(name, value)| [name, default_label(value)]),
    );
    added.extend(
        high.iter()
            .map(|&(name, value)| [name, default_label(value)]),
    );

    let unknown_detail = match (missing_one.len(), missing_both.len()) {
        (0, 0) => String::new(),
        (0, _) => "，全部为两侧缺值".into(),
        (_, 0) => "，全部为单侧缺值".into(),
        (one, both) => format!("，其中单侧缺值 {one} 项，两侧缺值 {both} 项"),
    };
    let counts = [
        changed.len(),
        added.len(),
        removed.len(),
        missing_one.len() + missing_both.len(),
    ];
    let [changes, additions, removals, unknowns] = counts;
    let summary = format!(
        "默认值变化 {changes} 项，仅目标清单有 {additions} 项，仅源清单有 {removals} 项，默认值待核实 {unknowns} 项{unknown_detail}。"
    );
    out.summary(&summary, Some(counts));
    let tasks = checklist.show(out, instance.is_some());
    write_changes(out, &changed, instance);
    write_sources(out, sources);
    let instance_summary =
        instance.map(|data| instance::review(out, data, Some(low_catalog), high_catalog));
    section(
        out,
        Group::Added,
        "仅目标清单有",
        ["参数名", "高版本默认值"],
        &added,
    );
    if !added.is_empty() {
        out.notice("仅目标清单有：结合目标构建说明，核对新增配置是否适用于本实例。");
    }
    section(
        out,
        Group::Removed,
        "仅源清单有",
        ["参数名", "低版本默认值"],
        &removed,
    );
    if !removed.is_empty() {
        out.notice("仅源清单有：先核对两侧采集完整性，再查目标构建说明，确认是否改名或废弃。");
    }
    if missing_one.is_empty() && missing_both.is_empty() {
        out.section(Group::Unknown, "默认值待核实", 0);
    }
    if !missing_one.is_empty() {
        section(
            out,
            Group::Unknown,
            "默认值待核实 · 单侧缺值",
            DEFAULT_HEADERS,
            &missing_one,
        );
    }
    if !missing_both.is_empty() {
        section(
            out,
            Group::Unknown,
            "默认值待核实 · 两侧缺值",
            ["参数名"],
            &missing_both,
        );
    }
    let mut terminal = format!("{tasks}\n{summary}");
    for [name, before, after] in changed.iter().take(5) {
        write!(
            terminal,
            "\n  {}  {} → {}",
            preview(name),
            preview(default_label(Some(before))),
            preview(default_label(Some(after)))
        )
        .unwrap();
        if let Some(data) = instance {
            let reason = data.rows.get(*name).map_or_else(
                || "实例未导出此参数".into(),
                |fields| instance::assess(data, fields, Some(Some(after))).reason,
            );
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

pub fn render(
    low: Option<Version<'_>>,
    high: Version<'_>,
    instance: Option<InstanceExport<'_>>,
    html: bool,
) -> (String, String, Checklist) {
    let source = low
        .as_ref()
        .map(|v| v.number)
        .or_else(|| instance.as_ref().map(|v| v.version))
        .unwrap_or("待核实");
    let checklist = Checklist::build(
        source,
        low.as_ref(),
        &high,
        instance.as_ref().map(|e| e.data),
    );
    if html {
        let mut page = crate::html::Page::new(
            source,
            high.number,
            instance.as_ref().map(|export| export.data),
        );
        let summary = write_review(&mut page, low, high, instance, &checklist);
        (page.finish(), summary, checklist)
    } else {
        let mut text = String::from("# 达梦数据库升级参数评审\n");
        let summary = write_review(&mut text, low, high, instance, &checklist);
        (text, summary, checklist)
    }
}

fn write_review(
    out: &mut impl Writer,
    low: Option<Version<'_>>,
    high: Version<'_>,
    instance: Option<InstanceExport<'_>>,
    checklist: &Checklist,
) -> String {
    let source_number = low
        .as_ref()
        .map(|v| v.number)
        .or_else(|| instance.as_ref().map(|i| i.version))
        .unwrap_or("待核实");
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
            out.notice(&notice);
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
    let summary = if let Some(low) = &low {
        compare(
            out,
            low.defaults,
            high.defaults,
            &sources,
            instance.as_ref().map(|export| export.data),
            checklist,
        )
    } else {
        let message = "源构建缺少默认参数清单，本次仅提供实例对照。";
        out.summary(message, None);
        write_sources(out, &sources);
        let mut summary = format!("{}\n{message}", checklist.show(out, instance.is_some()));
        if let Some(export) = instance {
            write!(
                summary,
                "\n{}",
                instance::review(out, export.data, None, high.defaults)
            )
            .unwrap();
        }
        summary
    };

    terminal.push_str(&summary);
    terminal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_plan() -> Checklist {
        let high = Version {
            number: "target",
            source: "test",
            verified: true,
            defaults: &[],
        };
        Checklist::build("source", None, &high, None)
    }

    fn defaults<'a>(entries: &[Entry<'a>]) -> Vec<Entry<'a>> {
        let mut sorted = entries.to_vec();
        sorted.sort_unstable_by_key(|&(name, _)| name);
        sorted
    }

    fn cell(value: &str) -> String {
        let mut result = String::new();
        append_cell(&mut result, value);
        result
    }

    #[test]
    fn compares_confirmed_values_and_keeps_unknowns_separate() {
        let old = defaults(&[
            ("SAME", Some("1")),
            ("CHANGE", Some("1")),
            ("LOW", Some("0")),
            ("BOTH_UNKNOWN", None),
            ("OLD_UNKNOWN", None),
            ("NEW_UNKNOWN", Some("X")),
        ]);
        let new = defaults(&[
            ("HIGH", None),
            ("CHANGE", Some("01")),
            ("SAME", Some("1")),
            ("BOTH_UNKNOWN", None),
            ("OLD_UNKNOWN", Some("X")),
            ("NEW_UNKNOWN", None),
        ]);
        let low = Version {
            number: "8.1.2.3",
            source: "old.csv",
            verified: true,
            defaults: &old,
        };
        let high = Version {
            number: "8.9.0.1",
            source: "new.csv",
            verified: true,
            defaults: &new,
        };
        let report = render(Some(low), high, None, false).0;
        assert!(report.contains("| 低版本默认参数清单 | 8.1.2.3 | old.csv |"));
        assert!(report.contains("| 高版本默认参数清单 | 8.9.0.1 | new.csv |"));
        assert!(report.contains("| HIGH | 待核实 |"));
        assert!(report.contains("| CHANGE | 1 | 01 |"));
        assert!(report.contains("| LOW | 0 |"));
        assert!(report.contains("默认值待核实 3 项，其中单侧缺值 2 项，两侧缺值 1 项。"));
        let (_, unknown) = report.split_once("## 默认值待核实 · 单侧缺值").unwrap();
        let (one, both) = unknown.split_once("## 默认值待核实 · 两侧缺值").unwrap();
        assert!(one.contains("| NEW_UNKNOWN | X | 待核实 |\n| OLD_UNKNOWN | 待核实 | X |"));
        assert_eq!(both.trim(), "| 参数名 |\n| --- |\n| BOTH_UNKNOWN |");
        assert!(!report.contains("SAME"));
        assert!(!report.contains("实例 CSV 对照"));
    }

    #[test]
    fn reports_only_the_missing_value_groups_present() {
        for (after, summary, heading) in [
            (
                None,
                "默认值待核实 1 项，全部为单侧缺值。",
                "## 默认值待核实 · 单侧缺值",
            ),
            (Some("1"), "默认值待核实 0 项。", "## 默认值待核实\n\n无。"),
        ] {
            let mut report = String::new();
            compare(
                &mut report,
                &[("P", Some("1"))],
                &[("P", after)],
                &[],
                None,
                &empty_plan(),
            );
            assert!(report.contains(summary));
            assert!(report.contains(heading));
            assert!(!report.contains("两侧缺值"));
        }
    }

    #[test]
    fn instance_rows_retain_exported_values_and_column_meanings() {
        let old = defaults(&[("P", Some("1")), ("SAME", Some("3"))]);
        let new = defaults(&[("P", Some("2")), ("SAME", Some("3"))]);
        let data = Instance {
            columns: vec!["PARA_VALUE".into(), "SESS_VALUE".into()],
            rows: [
                ("P".into(), vec!["2".into(), String::new()]),
                ("EXTRA".into(), vec!["99".into(), "x".into()]),
                ("SAME".into(), vec!["0".into(), "0".into()]),
            ]
            .into(),
        };
        let (report, _, _) = render(
            Some(Version {
                number: "v1",
                source: "a",
                verified: true,
                defaults: &old,
            }),
            Version {
                number: "v2",
                source: "b",
                verified: true,
                defaults: &new,
            },
            Some(InstanceExport {
                label: "源实例 CSV",
                version: "v1",
                source: "export.csv",
                data: &data,
            }),
            false,
        );
        let (_, details) = report.split_once("## 默认值不同").unwrap();
        let (comparison, instance) = details.split_once("## 实例 CSV 对照").unwrap();
        assert!(!comparison.contains("SAME"));
        assert!(!comparison.contains("EXTRA"));
        assert!(report.contains("## 仅目标清单有\n\n无。"));
        assert!(comparison.contains("| 参数名 | 低版本默认值 | 高版本默认值 | 实例 CSV · PARA_VALUE | 实例 CSV · SESS_VALUE |"));
        assert!(comparison.contains("| P | 1 | 2 | 2 | （空字段） |"));
        assert!(comparison.contains("| 源实例 CSV | v1 | export.csv |"));
        assert!(instance.contains("| 参数名 | 实例 CSV · PARA_VALUE | 实例 CSV · SESS_VALUE | 低版本默认值 | 高版本默认值 |"));
        assert!(instance.contains("| P | 2 | （空字段） | 1 | 2 |"));
        assert!(instance.contains("| EXTRA | 99 | x | 清单无此项 | 清单无此项 |"));
        assert!(instance.contains("| SAME | 0 | 0 | 3 | 3 |"));
    }

    #[test]
    fn inline_changes_escape_custom_columns_and_distinguish_missing_rows() {
        let instance = crate::input::instance("NAME,X|Y,NOTE\n p ,a|b,\n".as_bytes()).unwrap();
        let mut out = String::new();
        write_changes(
            &mut out,
            &[["P", "0", "1"], ["Q", "2", "3"]],
            Some(&instance),
        );
        assert!(out.contains("| 参数名 | 低版本默认值 | 高版本默认值 | 实例 CSV · X&#124;Y | 实例 CSV · NOTE | 实例判断 |\n| --- | --- | --- | --- | --- | --- |"));
        assert!(out.contains("| P | 0 | 1 | a&#124;b | （空字段） | 缺少运行值，缺少文件值 |\n"));
        assert!(out.contains("| Q | 2 | 3 | 实例未导出此参数 |  | 待补采 |\n"));

        out.clear();
        write_changes(&mut out, &[], Some(&instance));
        assert_eq!(out, "\n## 默认值不同\n\n无。\n");
    }

    #[test]
    fn standalone_instance_never_infers_source_defaults() {
        let high = defaults(&[("P", Some("5"))]);
        let data = Instance {
            columns: vec!["DEFAULT_VALUE".into()],
            rows: [("P".into(), vec!["5".into()])].into(),
        };
        let (report, _, _) = render(
            None,
            Version {
                number: "v2",
                source: "b",
                verified: true,
                defaults: &high,
            },
            Some(InstanceExport {
                label: "源实例 CSV",
                version: "v1",
                source: "a",
                data: &data,
            }),
            false,
        );
        assert!(!report.contains("## 默认值不同"));
        assert!(report.contains("| 源实例 CSV | v1 | a |"));
        assert!(report.contains("| P | 5 | 待核实 | 5 |"));
    }

    #[test]
    fn empty_or_exhausted_catalog_keeps_remaining_rows_in_order() {
        let entries = [("A", None), ("B", Some("0"))];
        let expected = "| A | 待核实 |\n| B | 0 |\n";
        for (low, high, title) in [
            (&[][..], &entries[..], "仅目标清单有"),
            (&entries[..], &[][..], "仅源清单有"),
        ] {
            let mut out = String::new();
            compare(&mut out, low, high, &[], None, &empty_plan());
            let relevant = out
                .split_once(&format!("## {title}"))
                .unwrap()
                .1
                .split("##")
                .next()
                .unwrap();
            assert!(relevant.contains(expected));
        }
    }

    #[test]
    fn protects_table_shape_and_literals() {
        assert_eq!(cell("ABC_X"), "ABC_X");
        assert_eq!(cell(" a  b \t"), "&nbsp;a&nbsp;&nbsp;b &#x2409;");
        assert_eq!(cell("value "), "value&nbsp;");
        assert_eq!(
            cell("| & <x>\n1\r2\r\n3"),
            "&#124; &amp; &lt;x&gt;<br>1<br>2<br>3"
        );
        assert_eq!(
            cell(r"_x_ [a](u) `b` *c* ~d~ \"),
            r"\_x\_ \[a\](u) \`b\` \*c\* \~d\~ \\"
        );
    }
}
