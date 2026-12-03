use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufRead, BufReader, Read};

#[derive(Debug, PartialEq, Eq)]
pub struct Instance {
    /// Original headers, in CSV order, excluding the parameter-name column.
    pub columns: Vec<String>,
    pub rows: BTreeMap<String, Vec<String>>,
}

impl Instance {
    pub fn value<'a>(&self, row: &'a [String], column: &str) -> Option<&'a str> {
        self.columns
            .iter()
            .position(|c| c.trim().eq_ignore_ascii_case(column))
            .map(|i| row[i].as_str())
            .filter(|v| !v.is_empty())
    }
}

pub fn bundle_line(input: &mut impl BufRead) -> Result<String, String> {
    let mut line = String::new();
    input
        .read_line(&mut line)
        .map_err(|e| format!("读取采集文件失败：{}", crate::diagnostic::io_error(&e)))?;
    Ok(line.trim_end_matches(['\n', '\r']).to_owned())
}

pub fn bundle_build(
    input: &mut impl BufRead,
    header: &str,
) -> Result<crate::releases::Build, String> {
    if bundle_line(input)?.trim_start_matches('\u{feff}') != header {
        return Err(format!("采集文件标识或格式版本不正确，需要 {header}"));
    }
    crate::releases::parse(&bundle_line(input)?)
}

pub fn instance_bundle(reader: impl Read) -> Result<(String, Instance), String> {
    let mut input = BufReader::new(reader);
    let build = bundle_build(&mut input, "DM-UPGRADE-INSTANCE 1")?;
    let count: usize = bundle_line(&mut input)?
        .parse()
        .map_err(|_| "实例包记录数无效")?;
    let data = instance(input)?;
    if data.columns != ["PARA_VALUE", "FILE_VALUE"] {
        return Err("实例包需要 PARA_VALUE、FILE_VALUE 两列".into());
    }
    if data.rows.len() != count {
        return Err(format!(
            "实例包记录数不符：预期 {count}，读出 {}",
            data.rows.len()
        ));
    }
    Ok((build.number(), data))
}

// The csv crate tolerates malformed quotes. Check the grammar while it fills
// its own buffer, so reading a large export does not require a second copy.
#[derive(Clone, Copy)]
enum Field {
    Start,
    Plain,
    Quoted,
    AfterQuote,
}

struct CheckedReader<R> {
    reader: R,
    field: Field,
    offset: usize,
}

impl<R: Read> Read for CheckedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let len = loop {
            match self.reader.read(buf) {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                result => break result?,
            }
        };
        if len == 0 {
            if matches!(self.field, Field::Quoted) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "CSV 引号字段未闭合",
                ));
            }
            return Ok(0);
        }
        let bytes = &buf[..len];
        if matches!(self.field, Field::Start | Field::Plain) && !bytes.contains(&b'"') {
            // Without quotes only the last separator matters to the next chunk.
            self.field = match bytes[len - 1] {
                b',' | b'\r' | b'\n' => Field::Start,
                _ => Field::Plain,
            };
        } else {
            for (index, byte) in bytes.iter().enumerate() {
                self.field = match (self.field, *byte) {
                    (Field::Start | Field::AfterQuote, b'"') => Field::Quoted,
                    (Field::Quoted, b'"') => Field::AfterQuote,
                    (Field::Quoted, _) => Field::Quoted,
                    (_, b',' | b'\r' | b'\n') => Field::Start,
                    (Field::AfterQuote, _) | (Field::Plain, b'"') => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("CSV 字节偏移 {} 处的引号格式有误", self.offset + index),
                        ));
                    }
                    _ => Field::Plain,
                };
            }
        }
        self.offset += len;
        Ok(len)
    }
}

pub fn instance(mut reader: impl Read) -> Result<Instance, String> {
    // Exclude a UTF-8 BOM from quote checking even on short pipe reads.
    let mut prefix = Vec::with_capacity(3);
    reader
        .by_ref()
        .take(3)
        .read_to_end(&mut prefix)
        .map_err(|err| crate::diagnostic::io_error(&err))?;
    let prefix = prefix.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&prefix);
    let mut csv = csv::Reader::from_reader(CheckedReader {
        reader: prefix.chain(reader),
        field: Field::Start,
        offset: 0,
    });
    let headers = csv.headers().map_err(crate::diagnostic::csv_error)?;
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
        if matches!(normalized.as_str(), "PARA_NAME" | "NAME") {
            if name_index.replace(index).is_some() {
                return Err("CSV 参数名列有歧义：PARA_NAME / NAME".into());
            }
        } else {
            columns.push(header.to_owned());
        }
    }
    let name_index = name_index.ok_or("CSV 缺少参数名列：PARA_NAME / NAME")?;
    if columns.is_empty() {
        return Err("CSV 仅包含参数名，缺少参数值列".into());
    }

    let mut rows = BTreeMap::new();
    let mut record = csv::StringRecord::new();
    let mut record_number = 0;
    while csv
        .read_record(&mut record)
        .map_err(crate::diagnostic::csv_error)?
    {
        record_number += 1;
        let name = record[name_index].trim().to_ascii_uppercase();
        if name.is_empty() {
            return Err(format!("CSV 第 {record_number} 条数据记录的参数名为空"));
        }
        let mut values = Vec::with_capacity(columns.len());
        values.extend(record.iter().take(name_index).map(str::to_owned));
        values.extend(record.iter().skip(name_index + 1).map(str::to_owned));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_streamed_input_across_single_byte_reads() {
        let data = "\u{feff}\"NAME\",X\r\n foo ,\"a,\"\"b\"\"\r\nc\"\r\nbar,\r\nbaz, ";
        struct OneByte<R> {
            input: R,
            interrupt: bool,
        }
        impl<R: Read> Read for OneByte<R> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.interrupt = !self.interrupt;
                if self.interrupt {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let limit = 1.min(buf.len());
                self.input.read(&mut buf[..limit])
            }
        }
        let parsed = instance(OneByte {
            input: data.as_bytes(),
            interrupt: false,
        })
        .unwrap();
        assert_eq!(parsed.rows["FOO"], ["a,\"b\"\r\nc"]);
        assert_eq!(parsed.rows["BAR"], [""]);
        assert_eq!(parsed.rows["BAZ"], [" "]);
        assert_eq!(
            parsed.rows.keys().map(String::as_str).collect::<Vec<_>>(),
            ["BAR", "BAZ", "FOO"]
        );
        let error = instance(OneByte {
            input: b"NAME,X\nkey,abc\"def".as_slice(),
            interrupt: false,
        })
        .unwrap_err();
        assert!(error.contains("14"), "{error}");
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
