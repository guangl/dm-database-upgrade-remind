//! Translate native error numbers before callers add operation and path context.
use std::error::Error;
use std::io;

const CATALOG: &str = include_str!("../scripts/io-errors.tsv");

pub fn io_error(error: &io::Error) -> String {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(current) = cause {
        if let Some(io) = current.downcast_ref::<io::Error>() {
            if let Some(number) = io.raw_os_error() {
                return describe(number, error);
            }
            // tempfile 3.x keeps the native number in its Display prefix but
            // omits the native error from source(). Verify the entire prefix
            // against the OS before using it; never interpret the path text.
            if io.get_ref().is_some()
                && let Some((prefix, _)) = io.to_string().split_once(" at path ")
                && let Some((_, suffix)) = prefix.rsplit_once(" (os error ")
                && let Some(number) = suffix.strip_suffix(')').and_then(|n| n.parse().ok())
                && std::io::Error::from_raw_os_error(number).to_string() == prefix
            {
                return describe(number, error);
            }
            cause = io.get_ref().map(|inner| inner as &dyn Error);
        } else {
            cause = current.source();
        }
    }
    error.to_string()
}

fn describe(number: i32, error: &io::Error) -> String {
    let column = if cfg!(windows) {
        3
    } else if cfg!(target_os = "macos") {
        2
    } else if cfg!(target_os = "linux") {
        1
    } else {
        0
    };
    let number = number.to_string();
    for row in CATALOG.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        if fields[column].split(',').any(|n| n == number) || fields[0] == "DMR-IO-999" {
            return format!("[{}] {}。{} 原因：{error}", fields[0], fields[4], fields[5]);
        }
    }
    unreachable!("the catalog includes a fallback")
}

pub fn csv_error(error: csv::Error) -> String {
    match error.kind() {
        csv::ErrorKind::Io(source) => io_error(source),
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_native_and_wrapped_storage_errors() {
        for (number, code) in [
            (if cfg!(windows) { 1117 } else { 5 }, "DMR-IO-001"),
            (if cfg!(windows) { 112 } else { 28 }, "DMR-IO-002"),
            (123456, "DMR-IO-999"),
        ] {
            let native = io::Error::from_raw_os_error(number);
            let wrapped = io::Error::new(native.kind(), format!("{native} at path \"file\""));
            for error in [native, wrapped] {
                let diagnostic = io_error(&error);
                assert!(diagnostic.contains(code) && diagnostic.contains(&number.to_string()));
            }
        }
        let input = io::Error::other("CSV 引号字段未闭合");
        assert_eq!(io_error(&input), input.to_string());
    }
}
