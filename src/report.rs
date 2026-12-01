use std::collections::BTreeSet;
use std::fmt::Write;

use crate::input::{Defaults, Instance};

pub struct Version<'a> {
    pub number: &'a str,
    pub source: &'a str,
    pub defaults: &'a Defaults,
}

pub struct InstanceExport<'a> {
    pub version: &'a str,
    pub source: &'a str,
    pub data: &'a Instance,
}

// Escape data before inserting it into a GitHub-flavored Markdown table.
// Line breaks stay in the original cell, including those from quoted CSV fields.
fn cell(value: &str) -> String {
    let mut escaped = String::new();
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
    escaped
}

fn default_cell(value: Option<&Option<String>>) -> String {
    match value {
        None => "清单无此项".into(),
        Some(None) => "待核实".into(),
        Some(Some(value)) => cell(value),
    }
}

fn section(out: &mut String, title: &str, headers: &[&str], rows: &[String]) {
    writeln!(out, "\n## {title}\n").unwrap();
    if rows.is_empty() {
        out.push_str("无。\n");
        return;
    }
    writeln!(out, "| {} |", headers.join(" | ")).unwrap();
    writeln!(out, "|{}", " --- |".repeat(headers.len())).unwrap();
    for row in rows {
        writeln!(out, "| {row} |").unwrap();
    }
}

pub fn render(
    low: Option<Version<'_>>,
    high: Version<'_>,
    instance: Option<InstanceExport<'_>>,
) -> String {
    let mut out = String::from("# 达梦数据库升级参数评审\n");
    let mut sources = Vec::new();
    if let Some(low) = &low {
        sources.push(format!(
            "低版本默认参数清单 | {} | {}",
            cell(low.number),
            cell(low.source)
        ));
    }
    sources.push(format!(
        "高版本默认参数清单 | {} | {}",
        cell(high.number),
        cell(high.source)
    ));
    if let Some(export) = &instance {
        sources.push(format!(
            "源实例 CSV | {} | {}",
            cell(export.version),
            cell(export.source)
        ));
    }
    section(
        &mut out,
        "版本与来源",
        &["数据", "完整版本号", "来源"],
        &sources,
    );

    if let Some(low) = &low {
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        let mut unknown = Vec::new();
        let names: BTreeSet<_> = low.defaults.keys().chain(high.defaults.keys()).collect();
        for name in names {
            let before = low.defaults.get(name);
            let after = high.defaults.get(name);
            let name = cell(name);
            match (before, after) {
                (None, Some(_)) => added.push(format!("{name} | {}", default_cell(after))),
                (Some(_), None) => removed.push(format!("{name} | {}", default_cell(before))),
                (Some(before_value), Some(after_value)) => {
                    let rows = if before_value.is_none() || after_value.is_none() {
                        &mut unknown
                    } else if before_value != after_value {
                        &mut changed
                    } else {
                        continue;
                    };
                    rows.push(format!(
                        "{name} | {} | {}",
                        default_cell(before),
                        default_cell(after)
                    ));
                }
                (None, None) => unreachable!("name comes from the union of both catalogs"),
            }
        }
        section(&mut out, "仅高版本有", &["参数名", "高版本默认值"], &added);
        section(
            &mut out,
            "仅低版本有",
            &["参数名", "低版本默认值"],
            &removed,
        );
        let headers = ["参数名", "低版本默认值", "高版本默认值"];
        section(&mut out, "默认值不同", &headers, &changed);
        section(&mut out, "默认值待核实", &headers, &unknown);
    }

    if let Some(export) = instance {
        let mut headers = vec![String::from("参数名")];
        headers.extend(
            export
                .data
                .columns
                .iter()
                .map(|c| format!("实例 CSV · {}", cell(c))),
        );
        headers.extend(["低版本默认值".into(), "高版本默认值".into()]);
        let mut rows = Vec::new();
        for (name, fields) in &export.data.rows {
            let mut row = vec![cell(name)];
            row.extend(fields.iter().map(|field| {
                if field.is_empty() {
                    "（空字段）".into()
                } else {
                    cell(field)
                }
            }));
            row.push(match &low {
                Some(low) => default_cell(low.defaults.get(name)),
                None => "待核实".into(),
            });
            row.push(default_cell(high.defaults.get(name)));
            rows.push(row.join(" | "));
        }
        let headers: Vec<_> = headers.iter().map(String::as_str).collect();
        section(&mut out, "实例 CSV 对照", &headers, &rows);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults(entries: &[(&str, Option<&str>)]) -> Defaults {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.map(str::to_string)))
            .collect()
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
            defaults: &old,
        };
        let high = Version {
            number: "8.9.0.1",
            source: "new.csv",
            defaults: &new,
        };
        let report = render(Some(low), high, None);
        assert!(report.contains("| 低版本默认参数清单 | 8.1.2.3 | old.csv |"));
        assert!(report.contains("| 高版本默认参数清单 | 8.9.0.1 | new.csv |"));
        assert!(report.contains("| HIGH | 待核实 |"));
        assert!(report.contains("| CHANGE | 1 | 01 |"));
        assert!(report.contains("| LOW | 0 |"));
        assert!(report.contains("| BOTH_UNKNOWN | 待核实 | 待核实 |\n| NEW_UNKNOWN | X | 待核实 |\n| OLD_UNKNOWN | 待核实 | X |"));
        assert!(!report.contains("SAME"));
        assert!(!report.contains("实例 CSV 对照"));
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
        let report = render(
            Some(Version {
                number: "v1",
                source: "a",
                defaults: &old,
            }),
            Version {
                number: "v2",
                source: "b",
                defaults: &new,
            },
            Some(InstanceExport {
                version: "v1",
                source: "export.csv",
                data: &data,
            }),
        );
        let (comparison, instance) = report.split_once("## 实例 CSV 对照").unwrap();
        assert!(!comparison.contains("SAME"));
        assert!(!comparison.contains("EXTRA"));
        assert!(comparison.contains("## 仅高版本有\n\n无。"));
        assert!(comparison.contains("| P | 1 | 2 |"));
        assert!(comparison.contains("| 源实例 CSV | v1 | export.csv |"));
        assert!(instance.contains("| 参数名 | 实例 CSV · PARA_VALUE | 实例 CSV · SESS_VALUE | 低版本默认值 | 高版本默认值 |"));
        assert!(instance.contains("| P | 2 | （空字段） | 1 | 2 |"));
        assert!(instance.contains("| EXTRA | 99 | x | 清单无此项 | 清单无此项 |"));
        assert!(instance.contains("| SAME | 0 | 0 | 3 | 3 |"));
    }

    #[test]
    fn standalone_instance_never_infers_source_defaults() {
        let high = defaults(&[("P", Some("5"))]);
        let data = Instance {
            columns: vec!["DEFAULT_VALUE".into()],
            rows: [("P".into(), vec!["5".into()])].into(),
        };
        let report = render(
            None,
            Version {
                number: "v2",
                source: "b",
                defaults: &high,
            },
            Some(InstanceExport {
                version: "v1",
                source: "a",
                data: &data,
            }),
        );
        assert!(!report.contains("## 默认值不同"));
        assert!(report.contains("| 源实例 CSV | v1 | a |"));
        assert!(report.contains("| P | 5 | 待核实 | 5 |"));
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
