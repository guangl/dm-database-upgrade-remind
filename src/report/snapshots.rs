use super::{InstanceExport, Writer};
use std::fmt::Write;

// instance_bundle validates both the column order and the width of every row.
fn values(row: &[String]) -> [&str; 2] {
    [&row[0], &row[1]].map(|s| {
        if s.is_empty() {
            "（空字段）"
        } else {
            s.as_str()
        }
    })
}

pub(crate) fn render(before: InstanceExport<'_>, after: InstanceExport<'_>) -> (String, bool) {
    let mut run = Vec::new();
    let mut file = Vec::new();
    let mut both = Vec::new();
    let mut only_before = Vec::new();
    let mut only_after = Vec::new();
    let mut identical = 0;
    let missing = ["（未采集到该参数）"; 2];
    let before_rows = &before.data.rows;
    let after_rows = &after.data.rows;
    for (name, old) in before_rows {
        let Some(new) = after_rows.get(name) else {
            only_before.push((name, values(old), missing));
            continue;
        };
        let detail = (name, values(old), values(new));
        match (old[0] != new[0], old[1] != new[1]) {
            (true, false) => run.push(detail),
            (false, true) => file.push(detail),
            (true, true) => both.push(detail),
            (false, false) => identical += 1,
        }
    }
    for (name, new) in after_rows {
        if !before_rows.contains_key(name) {
            only_after.push((name, missing, values(new)));
        }
    }

    let mut report = String::from("# 实例参数快照对照\n\n");
    let groups = [
        ("仅运行值变化", run),
        ("仅文件值变化", file),
        ("运行值和文件值均变化", both),
        ("仅前次采集有", only_before),
        ("仅后次采集有", only_after),
    ];
    for (label, rows) in &groups {
        write!(report, "{label} {} 项，", rows.len()).unwrap();
    }
    writeln!(report, "两项值均相同 {identical} 项。\n").unwrap();
    report.header(["快照", "基线版本号", "采集包来源", "参数项数"]);
    for export in [before, after] {
        report.row([
            export.label,
            export.version,
            export.source,
            &export.data.rows.len().to_string(),
        ]);
    }
    report
        .notice("实例包未记录实例标识，请核对两次采集的来源。空字段无法区分 SQL NULL 与空字符串。");
    let changed = groups.iter().any(|(_, rows)| !rows.is_empty());
    for (label, rows) in groups {
        if rows.is_empty() {
            continue;
        }
        writeln!(report, "\n## {label}\n").unwrap();
        report.header([
            "参数名",
            "前次运行值",
            "后次运行值",
            "前次文件值",
            "后次文件值",
        ]);
        for (name, [old_run, old_file], [new_run, new_file]) in rows {
            report.row([name.as_str(), old_run, new_run, old_file, new_file]);
        }
    }
    (report, changed)
}
