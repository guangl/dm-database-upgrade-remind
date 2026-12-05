use super::push_escaped;
use crate::input::Instance;
use std::collections::BTreeMap;

const NOTES: &str = include_str!("../../catalogs/parameter-notes.tsv");
const SOURCES: &str = include_str!("../../catalogs/note-sources.tsv");

#[derive(Clone, Copy)]
struct Source {
    title: &'static str,
    url: Option<&'static str>,
}

struct Note<'a> {
    sources: Vec<Source>,
    text: &'a str,
}

#[derive(Default)]
pub(super) struct Notes<'a>(BTreeMap<&'a str, Vec<Note<'a>>>);

// Like csv.DictReader in the Pages generator: skip the header and empty records,
// not whitespace inside fields.
fn tsv_rows(input: &str) -> impl Iterator<Item = &str> {
    input.lines().skip(1).filter(|line| !line.is_empty())
}

impl<'a> Notes<'a> {
    pub(super) fn new(low: &str, high: &str, instance: Option<&'a Instance>) -> Self {
        let mut sources = BTreeMap::<_, Vec<Source>>::new();
        for line in tsv_rows(SOURCES) {
            let mut fields = line.splitn(4, '\t');
            let reference = fields.next().unwrap();
            let version = fields.next().expect("missing note source version");
            let title = fields.next().expect("missing note source title");
            let url = fields.next().expect("missing note source URL");
            if ["*", low, high].contains(&version) {
                sources.entry(reference).or_default().push(Source {
                    title,
                    url: url.starts_with("https://").then_some(url),
                });
            }
        }
        let mut notes = Self::default();
        for line in tsv_rows(NOTES) {
            let mut fields = line.splitn(3, '\t');
            let name = fields.next().unwrap();
            let reference = fields.next().expect("missing parameter note reference");
            let text = fields.next().expect("missing parameter description");
            if let Some(citations) = sources.get(reference) {
                notes.0.entry(name).or_default().push(Note {
                    sources: citations.clone(),
                    text,
                });
            }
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
                        sources: vec![Source {
                            title: "源实例 CSV · DESCRIPTION",
                            url: None,
                        }],
                        text,
                    });
                }
            }
        }
        notes
    }

    pub(super) fn write_cell(&self, table: &mut String, name: &str) {
        table.push_str("<td><details><summary>");
        push_escaped(table, name);
        table.push_str("</summary>");
        if let Some(notes) = self.0.get(name) {
            for note in notes {
                table.push_str("<p class=\"description\">");
                push_escaped(table, note.text);
                table.push_str("</p><small>");
                for (index, source) in note.sources.iter().enumerate() {
                    if index != 0 {
                        table.push('、');
                    }
                    if let Some(url) = source.url {
                        table.push_str("<a href=\"");
                        for (index, part) in url.split('"').enumerate() {
                            if index != 0 {
                                table.push_str("&quot;");
                            }
                            push_escaped(table, part);
                        }
                        table.push_str("\">");
                    }
                    push_escaped(table, source.title);
                    if source.url.is_some() {
                        table.push_str("</a>");
                    }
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
    use crate::catalog::{BASE_80, BASE_116};

    #[test]
    fn lookup_preserves_build_specific_meanings_and_instance_provenance() {
        let data = crate::input::instance(
            "NAME, description \nUSER_PARAM,<instance & note>\nEMPTY, \n".as_bytes(),
        )
        .unwrap();
        let notes = Notes::new("custom source", BASE_116, Some(&data));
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
        for (low, high) in [(BASE_80, BASE_116), (BASE_116, BASE_80)] {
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
