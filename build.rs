use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for build in ["8.1.4.80-pack24", "8.1.4.116-pack6"] {
        let path = format!("catalogs/{build}.csv");
        println!("cargo:rerun-if-changed={path}");
        let mut csv = csv::Reader::from_path(&path).expect(&path);
        let headers = csv.headers().expect(&path);
        assert!(
            headers.iter().eq(["NAME", "DEFAULT_VALUE"]),
            "{path}: invalid headers"
        );
        let mut rows = BTreeMap::new();
        for record in csv.records() {
            let record = record.expect(&path);
            let name = &record[0];
            assert!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_'),
                "{path}: invalid parameter name {name:?}"
            );
            let value = &record[1];
            let previous = rows.insert(
                name.to_owned(),
                (!value.is_empty()).then(|| value.to_owned()),
            );
            assert!(previous.is_none(), "{path}: duplicate parameter {name}");
        }
        assert!(!rows.is_empty(), "{path}: empty catalog");

        let mut table = String::from("&[\n");
        for (name, default) in rows {
            writeln!(table, "    ({name:?}, {default:?}),").unwrap();
        }
        table.push_str("]\n");
        fs::write(out_dir.join(format!("{build}.rs")), table).unwrap();
    }
}
