use super::*;

fn compare_catalogs(low: &[Entry<'_>], high: &[Entry<'_>]) -> String {
    render(
        Some(Version {
            number: "source",
            source: "old.csv",
            verified: true,
            defaults: low,
        }),
        Version {
            number: "target",
            source: "new.csv",
            verified: true,
            defaults: high,
        },
        None,
        Format::Markdown,
    )
    .report
    .unwrap()
}

fn defaults<'a>(entries: &[Entry<'a>]) -> Vec<Entry<'a>> {
    let mut sorted = entries.to_vec();
    sorted.sort_unstable_by_key(|&(name, _)| name);
    sorted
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
    let report = render(Some(low), high, None, Format::Markdown)
        .report
        .unwrap();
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
        let report = compare_catalogs(&[("P", Some("1"))], &[("P", after)]);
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
    let report = render(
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
        Format::Markdown,
    )
    .report
    .unwrap();
    let (_, details) = report.split_once("## 默认值不同").unwrap();
    let (comparison, instance) = details.split_once("## 实例 CSV 对照").unwrap();
    assert!(!comparison.contains("SAME"));
    assert!(!comparison.contains("EXTRA"));
    assert!(report.contains("## 仅目标清单有\n\n无。"));
    assert!(comparison.contains(
        "| 参数名 | 低版本默认值 | 高版本默认值 | 实例 CSV · PARA_VALUE | 实例 CSV · SESS_VALUE |"
    ));
    assert!(comparison.contains("| P | 1 | 2 | 2 | （空字段） |"));
    assert!(comparison.contains("| 源实例 CSV | v1 | export.csv |"));
    assert!(instance.contains(
        "| 参数名 | 实例 CSV · PARA_VALUE | 实例 CSV · SESS_VALUE | 低版本默认值 | 高版本默认值 |"
    ));
    assert!(instance.contains("| P | 2 | （空字段） | 1 | 2 |"));
    assert!(instance.contains("| EXTRA | 99 | x | 清单无此项 | 清单无此项 |"));
    assert!(instance.contains("| SAME | 0 | 0 | 3 | 3 |"));
}

#[test]
fn inline_changes_escape_custom_columns_and_distinguish_missing_rows() {
    let instance = crate::input::instance("NAME,X|Y,NOTE\n p ,a|b,\n".as_bytes()).unwrap();
    let mut out = String::new();
    let low = [("P", Some("0")), ("Q", Some("2"))];
    let high = [("P", Some("1")), ("Q", Some("3"))];
    let diff = CatalogDiff::between(&low, &high);
    let assessed = InstanceReview::new(&instance, Some(&low), &high);
    write_changes(&mut out, &diff.changed, Some(&assessed));
    assert!(out.contains("| 参数名 | 低版本默认值 | 高版本默认值 | 实例 CSV · X&#124;Y | 实例 CSV · NOTE | 实例判断 |\n| --- | --- | --- | --- | --- | --- |"));
    assert!(out.contains("| P | 0 | 1 | a&#124;b | （空字段） | 缺少运行值，缺少文件值 |\n"));
    assert!(out.contains("| Q | 2 | 3 | 实例未导出此参数 |  | 待补采 |\n"));

    out.clear();
    write_changes(&mut out, &[], Some(&assessed));
    assert_eq!(out, "\n## 默认值不同\n\n无。\n");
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
            verified: true,
            defaults: &high,
        },
        Some(InstanceExport {
            label: "源实例 CSV",
            version: "v1",
            source: "a",
            data: &data,
        }),
        Format::Markdown,
    )
    .report
    .unwrap();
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
        let out = compare_catalogs(low, high);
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
fn terminal_review_skips_the_report_and_preserves_the_summary_and_checklist() {
    let instance =
        crate::input::instance("NAME,PARA_VALUE,FILE_VALUE\nA,0,1\nB,2,2\n".as_bytes()).unwrap();
    for has_source in [false, true] {
        let review = |format| {
            render(
                has_source.then_some(Version {
                    number: "v1",
                    source: "old.csv",
                    verified: false,
                    defaults: &[("A", Some("0")), ("B", Some("2"))],
                }),
                Version {
                    number: "v2",
                    source: "new.csv",
                    verified: false,
                    defaults: &[("A", Some("1")), ("B", Some("2"))],
                },
                Some(InstanceExport {
                    label: "源实例 CSV",
                    version: "v1",
                    source: "instance.csv",
                    data: &instance,
                }),
                format,
            )
        };
        let full = review(Format::Markdown);
        let terminal = review(Format::Summary);
        assert!(terminal.report.is_none());
        assert_eq!(terminal.summary, full.summary);
        assert_eq!(
            terminal.checklist.template().unwrap(),
            full.checklist.template().unwrap()
        );
    }
}
