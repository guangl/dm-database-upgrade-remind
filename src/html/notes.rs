use super::escape;
use crate::input::Instance;
use std::collections::BTreeMap;
use std::fmt::Write;

const PACK24: &str = "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24";
const PACK6: &str = "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6";
const NOTES: &str = include_str!("../../catalogs/parameter-notes.tsv");
const STORAGE: &str = "https://eco.dameng.com/document/dm/zh-cn/pm/physical-storage.html";
const INIT: &str = "https://eco.dameng.com/document/dm/zh-cn/pm/dminit-parameters.html";

struct Note<'a> {
    source: &'static str,
    url: Option<&'static str>,
    text: &'a str,
}

#[derive(Default)]
pub(super) struct Notes<'a>(BTreeMap<&'a str, Vec<Note<'a>>>);

impl<'a> Notes<'a> {
    pub(super) fn new(low: &str, high: &str, instance: Option<&'a Instance>) -> Self {
        let versions = [low, high];
        let pack24 = versions.contains(&PACK24);
        let pack6 = versions.contains(&PACK6);
        let mut notes = Self::default();
        for line in NOTES.lines().skip(1) {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next().unwrap();
            let reference = fields.next().expect("missing parameter note reference");
            let text = fields.next().expect("missing parameter description");
            let (source, url) = match reference {
                "both" if pack24 && pack6 => ("8.1.4.80 Pack24、8.1.4.116 Pack6 发行包注释", None),
                "both" | "pack24" if pack24 => ("8.1.4.80 Pack24 发行包注释", None),
                "both" | "pack6" if pack6 => ("8.1.4.116 Pack6 发行包注释", None),
                "storage" => ("达梦手册 · DM 物理存储结构", Some(STORAGE)),
                "init" => ("达梦手册 · 初始化参数", Some(INIT)),
                _ => continue,
            };
            notes
                .0
                .entry(name)
                .or_default()
                .push(Note { source, url, text });
        }
        if let Some(data) = instance
            && let Some(index) = data
                .columns
                .iter()
                .position(|c| c.trim().eq_ignore_ascii_case("DESCRIPTION"))
        {
            for (name, row) in &data.rows {
                let text = row[index].trim();
                if !text.is_empty() {
                    notes.0.entry(name).or_default().push(Note {
                        source: "源实例 CSV · DESCRIPTION",
                        url: None,
                        text,
                    });
                }
            }
        }
        notes
    }

    pub(super) fn write_cell(&self, table: &mut String, name: &str) {
        write!(table, "<td><details><summary>{}</summary>", escape(name)).unwrap();
        if let Some(notes) = self.0.get(name) {
            for note in notes {
                write!(
                    table,
                    "<p class=\"description\">{}</p><small>",
                    escape(note.text)
                )
                .unwrap();
                if let Some(url) = note.url {
                    write!(table, "<a href=\"{url}\">{}</a>", note.source).unwrap();
                } else {
                    table.push_str(note.source);
                }
                table.push_str("</small>");
            }
        } else {
            table.push_str("<p>用途待核实。可从对应构建的 V$DM_INI 查询 DESCRIPTION。</p>");
        }
        table.push_str("</details></td>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_preserves_build_specific_meanings_and_instance_provenance() {
        let data = crate::input::instance(
            "NAME, description \nUSER_PARAM,<instance & note>\nEMPTY, \n".as_bytes(),
        )
        .unwrap();
        let notes = Notes::new("custom source", PACK6, Some(&data));
        let mut cell = String::new();
        notes.write_cell(&mut cell, "CHAR_CHECK_INTEGRATED");
        assert!(cell.contains("1 执行检查") && !cell.contains("默认策略"));
        cell.clear();
        notes.write_cell(&mut cell, "USER_PARAM");
        assert!(cell.contains("&lt;instance &amp; note&gt;") && cell.contains("源实例 CSV"));
        cell.clear();
        notes.write_cell(&mut cell, "EMPTY");
        assert!(cell.contains("用途待核实"));
    }

    #[test]
    fn notes_cover_the_builtin_review_in_both_directions() {
        for (low, high) in [(PACK24, PACK6), (PACK6, PACK24)] {
            let notes = Notes::new(low, high, None);
            let before: BTreeMap<_, _> = crate::catalog::find(low)
                .unwrap()
                .defaults
                .iter()
                .copied()
                .collect();
            let after: BTreeMap<_, _> = crate::catalog::find(high)
                .unwrap()
                .defaults
                .iter()
                .copied()
                .collect();
            for name in before.keys().chain(after.keys()) {
                if before.get(name) != after.get(name) || before[name].is_none() {
                    assert!(notes.0.contains_key(name), "missing description for {name}");
                }
            }
            assert_eq!(notes.0["CHAR_CHECK_INTEGRATED"].len(), 2);
        }
    }
}
