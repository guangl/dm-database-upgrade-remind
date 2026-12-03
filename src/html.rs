mod notes;

use crate::input::Instance;
use crate::report::{Group, Writer};
use std::fmt::Write;

fn push_escaped(out: &mut String, text: &str) {
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        let entity = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            _ => continue,
        };
        out.push_str(&text[start..index]);
        out.push_str(entity);
        start = index + 1;
    }
    out.push_str(&text[start..]);
}

impl Group {
    fn id(&self) -> &'static str {
        match self {
            Self::Tasks => "tasks",
            Self::Changed => "changed",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Unknown => "unknown",
            Self::Instance | Self::Aligned => "instance",
            Self::Sources => "sources",
        }
    }
}

pub struct Page<'a> {
    notes: notes::Notes<'a>,
    body: String,
    sources: String,
    is_source: bool,
    instance_rows: Option<usize>,
}

impl<'a> Page<'a> {
    pub fn new(low: &str, high: &str, instance: Option<&'a Instance>) -> Self {
        let mut body = String::from(
            r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>达梦数据库升级参数评审</title><style>"#,
        );
        body.push_str(include_str!("html/report.css"));
        body.push_str(r##"</style></head><body><header><div class="frame top"><span class="brand"><i aria-hidden="true"></i>dm-database-upgrade-remind</span><a href="#sources">版本与来源 ↓</a></div></header><main class="frame"><h1>达梦数据库升级参数评审</h1><dl class="versions">"##);
        for (label, value) in [("源构建", low), ("目标构建", high)] {
            write!(body, "<div><dt>{label}</dt><dd>").unwrap();
            push_escaped(&mut body, value);
            body.push_str("</dd></div>");
        }
        body.push_str("</dl>");
        Self {
            body,
            sources: String::new(),
            is_source: false,
            notes: notes::Notes::new(low, high, instance),
            instance_rows: instance.map(|data| data.rows.len()),
        }
    }

    fn table(&mut self) -> &mut String {
        if self.is_source {
            &mut self.sources
        } else {
            &mut self.body
        }
    }

    fn metric(&mut self, group: Group, label: &str, count: usize) {
        write!(self.body, r#"<button type="button" class="metric" data-filter="{}" aria-pressed="false" disabled><span>{label}</span><strong>{count}</strong></button>"#, group.id()).unwrap();
    }

    pub fn finish(mut self) -> String {
        self.body.push_str(&self.sources);
        self.body.push_str("</main><script>");
        self.body.push_str(include_str!("html/report.js"));
        self.body.push_str("</script></body></html>\n");
        self.body
    }
}

impl Writer for Page<'_> {
    fn begin_fold(&mut self, rows: usize) {
        write!(
            self.body,
            r#"<details class="aligned"><summary>与目标一致（{rows} 项）</summary>"#
        )
        .unwrap();
    }

    fn end_fold(&mut self) {
        self.body.push_str("</details>");
    }

    fn notice(&mut self, message: &str) {
        self.body.push_str("<p class=\"notice\">");
        push_escaped(&mut self.body, message);
        self.body.push_str("</p>");
    }

    fn summary(&mut self, message: &str, counts: Option<[usize; 4]>) {
        if counts.is_none() {
            self.notice(message);
        }
        self.body
            .push_str(r#"<div class="metrics" role="group" aria-label="按类别筛选">"#);
        if let Some([changes, additions, removals, unknowns]) = counts {
            self.metric(Group::Changed, "默认值变化", changes);
            self.metric(Group::Added, "仅目标清单有", additions);
            self.metric(Group::Removed, "仅源清单有", removals);
            self.metric(Group::Unknown, "默认值待核实", unknowns);
        }
        if let Some(rows) = self.instance_rows {
            self.metric(Group::Instance, "实例 CSV 对照", rows);
        }
        self.body.push_str(r#"</div><div class="controls" hidden><label for="query">查询参数</label><input type="search" id="query" placeholder="输入参数名或说明关键词" autocomplete="off" spellcheck="false"><button type="button" id="reset">清除筛选</button><output id="matches" aria-live="polite"></output></div><p id="empty" hidden>没有匹配的记录</p>"#);
    }

    fn section(&mut self, group: Group, title: &str, rows: usize) {
        // Zero counts remain visible in the summary; omit empty detail tables.
        if rows == 0 {
            return;
        }
        self.is_source = matches!(group, Group::Sources);
        if self.is_source {
            self.sources.push_str(r#"<section id="sources">"#);
        } else {
            write!(self.body, r#"<section data-group="{}">"#, group.id()).unwrap();
        }
        write!(self.table(), r#"<h2>{title} <small>{rows} 项</small></h2><div class="scroll"><table aria-label="{title}">"#).unwrap();
    }

    fn header<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>) {
        let table = self.table();
        table.push_str("<thead><tr>");
        for field in fields {
            table.push_str("<th scope=\"col\">");
            push_escaped(table, field);
            table.push_str("</th>");
        }
        table.push_str("</tr></thead><tbody>");
    }

    fn row<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>) {
        self.table().push_str("<tr>");
        let mut fields = fields.into_iter();
        if !self.is_source
            && let Some(name) = fields.next()
        {
            self.notes.write_cell(&mut self.body, name);
        }
        let table = self.table();
        for field in fields {
            table.push_str("<td>");
            push_escaped(table, field);
            table.push_str("</td>");
        }
        table.push_str("</tr>");
    }

    fn end(&mut self) {
        self.table().push_str("</tbody></table></div></section>");
    }
}
