use std::collections::{BTreeMap, HashSet};
use std::io::Read;

pub type Defaults = BTreeMap<String, Option<String>>;

#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    /// Original headers, in CSV order, excluding the parameter-name column.
    pub columns: Vec<String>,
    pub rows: BTreeMap<String, Vec<String>>,
}

// The csv reader accepts unterminated quoted fields. Reject them before they
// can fold subsequent parameter records into a single apparent default value.
fn check_quotes(input: &[u8]) -> Result<(), String> {
    enum Field {
        Start,
        Plain,
        Quoted,
        AfterQuote,
    }
    let mut field = Field::Start;
    for (offset, byte) in input.iter().enumerate() {
        field = match (field, *byte) {
            (Field::Start | Field::AfterQuote, b'"') => Field::Quoted,
            (Field::Quoted, b'"') => Field::AfterQuote,
            (Field::Quoted, _) => Field::Quoted,
            (_, b',' | b'\r' | b'\n') => Field::Start,
            (Field::AfterQuote, _) | (Field::Plain, b'"') => {
                return Err(format!("CSV 字节偏移 {offset} 处的引号格式有误"));
            }
            _ => Field::Plain,
        };
    }
    if matches!(field, Field::Quoted) {
        return Err("CSV 引号字段未闭合".into());
    }
    Ok(())
}

fn read_table(mut reader: impl Read, name_headers: &[&str]) -> Result<Instance, String> {
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    let input = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    check_quotes(input)?;
    let mut csv = csv::Reader::from_reader(input);
    let headers = csv.headers().map_err(|err| err.to_string())?;
    let mut seen = HashSet::new();
    let mut name_index = None;
    let mut columns = Vec::new();

    for (index, header) in headers.iter().enumerate() {
        let normalized = header.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return Err(format!("CSV 第 {} 列缺少列名", index + 1));
        }
        if !seen.insert(normalized.clone()) {
            return Err(format!("CSV 列名重复：{normalized}"));
        }
        if name_headers.contains(&normalized.as_str()) {
            if name_index.replace(index).is_some() {
                return Err(format!("CSV 参数名列有歧义：{}", name_headers.join(" / ")));
            }
        } else {
            columns.push(header.to_owned());
        }
    }
    let name_index =
        name_index.ok_or_else(|| format!("CSV 缺少参数名列：{}", name_headers.join(" / ")))?;
    if columns.is_empty() {
        return Err("CSV 仅包含参数名，缺少参数值列".into());
    }

    let mut rows = BTreeMap::new();
    for (index, record) in csv.records().enumerate() {
        let record = record.map_err(|err| err.to_string())?;
        let name = record[name_index].trim().to_ascii_uppercase();
        if name.is_empty() {
            return Err(format!("CSV 第 {} 条数据记录的参数名为空", index + 1));
        }
        let values = record
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != name_index)
            .map(|(_, value)| value.to_owned())
            .collect();
        match rows.entry(name) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(values);
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                return Err(format!("CSV 参数名重复：{}", entry.key()));
            }
        }
    }
    if rows.is_empty() {
        return Err("CSV 没有参数记录".into());
    }
    Ok(Instance { columns, rows })
}

pub fn defaults(reader: impl Read) -> Result<Defaults, String> {
    let table = read_table(reader, &["NAME"])?;
    let value_index = table
        .columns
        .iter()
        .position(|header| header.trim().eq_ignore_ascii_case("DEFAULT_VALUE"))
        .ok_or("默认清单缺少 DEFAULT_VALUE 列")?;
    Ok(table
        .rows
        .into_iter()
        .map(|(name, mut values)| {
            let value = values.swap_remove(value_index);
            (name, (!value.is_empty()).then_some(value))
        })
        .collect())
}

pub fn instance(reader: impl Read) -> Result<Instance, String> {
    read_table(reader, &["PARA_NAME", "NAME"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_named_column_and_preserve_value_text() {
        let input = "\u{feff}source, default_value ,Name\r\nfile,\" a,\"\"b\"\"\r\nc \", foo \r\nfile,,bar\r\nfile, ,baz\r\nfile,0,qux\r\n";
        let values = defaults(input.as_bytes()).unwrap();
        assert_eq!(values["FOO"].as_deref(), Some(" a,\"b\"\r\nc "));
        assert_eq!(values["BAR"], None);
        assert_eq!(values["BAZ"].as_deref(), Some(" "));
        assert_eq!(values["QUX"].as_deref(), Some("0"));
    }

    #[test]
    fn instance_retains_field_names_order_and_exact_cells() {
        for name_header in ["PARA_NAME", " name "] {
            let input =
                format!(" Sess_Value ,{name_header},default_value,中文\n\",\", foo , 0 ,\n");
            let data = instance(input.as_bytes()).unwrap();
            assert_eq!(data.columns, [" Sess_Value ", "default_value", "中文"]);
            assert_eq!(data.rows["FOO"], [",", " 0 ", ""]);
        }
    }

    #[test]
    fn invalid_tables_report_the_problem() {
        for (input, expected) in [
            ("", "缺少参数名列"),
            ("PARAM,VALUE\na,b", "缺少参数名列"),
            ("NAME\na", "缺少参数值列"),
            ("NAME,VALUE\n", "没有参数记录"),
            ("NAME,VALUE,\na,b,c", "缺少列名"),
            ("NAME,VALUE, value \na,b,c", "列名重复"),
            ("NAME,PARA_NAME,X\na,b,c", "有歧义"),
            ("NAME,X\n ,b", "参数名为空"),
            ("NAME,X\na,b\n A ,c", "参数名重复：A"),
        ] {
            assert!(
                instance(input.as_bytes()).unwrap_err().contains(expected),
                "{input:?}"
            );
        }
        let error = defaults("name,value\na,7".as_bytes()).unwrap_err();
        assert!(error.contains("缺少 DEFAULT_VALUE"), "{error}");
    }

    #[test]
    fn malformed_quotes_do_not_silently_merge_or_change_records() {
        for input in [
            "NAME,V\na,\"start\nb,123",
            "NAME,V\na,\"bad\"x",
            "NAME,V\na,bad\"quote",
        ] {
            assert!(instance(input.as_bytes()).unwrap_err().contains("引号"));
        }
    }

    #[test]
    fn read_failure_preserves_the_cause() {
        struct BrokenReader;
        impl Read for BrokenReader {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("read failed"))
            }
        }
        assert_eq!(instance(BrokenReader).unwrap_err(), "read failed");
    }

    #[test]
    fn invalid_utf8_and_inconsistent_record_width_are_rejected() {
        for input in [
            &b"NAME,\xff\np,v"[..],
            &b"NAME,V\nx,\xff"[..],
            &b"NAME,V\nx"[..],
            &b"NAME,V\nx,x,y"[..],
        ] {
            assert!(instance(input).is_err());
        }
    }
}
