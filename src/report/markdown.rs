use super::{Group, Writer};
use std::fmt::Write;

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

#[cfg(test)]
mod tests {
    use super::*;
    fn cell(value: &str) -> String {
        let mut result = String::new();
        append_cell(&mut result, value);
        result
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
