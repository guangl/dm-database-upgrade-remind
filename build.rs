use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

const HEADERS: [&str; 8] = [
    "version",
    "build_id",
    "platform",
    "source",
    "package",
    "package_sha256",
    "snapshot",
    "snapshot_sha256",
];

fn snapshot_name_is_safe(name: &str) -> bool {
    name.strip_suffix(".csv").is_some_and(|stem| {
        !stem.is_empty()
            && !stem.starts_with('.')
            && !name.eq_ignore_ascii_case("versions.csv")
            && stem
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    })
}

fn append_defaults(code: &mut String, path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
    let metadata = fs::symlink_metadata(path).unwrap_or_else(|err| panic!("{path:?}: {err}"));
    assert!(
        metadata.file_type().is_file(),
        "{path:?}: expected a regular snapshot file"
    );
    let mut csv = csv::Reader::from_path(path).unwrap_or_else(|err| panic!("{path:?}: {err}"));
    let headers = csv.headers().expect("snapshot headers");
    assert!(
        headers.iter().eq(["NAME", "DEFAULT_VALUE"]),
        "{path:?}: invalid headers"
    );

    let mut rows = BTreeMap::new();
    for record in csv.records() {
        let record = record.unwrap_or_else(|err| panic!("{path:?}: {err}"));
        let name = &record[0];
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_'),
            "{path:?}: invalid parameter name {name:?}"
        );
        let value = &record[1];
        let previous = rows.insert(
            name.to_owned(),
            (!value.is_empty()).then(|| value.to_owned()),
        );
        assert!(previous.is_none(), "{path:?}: duplicate parameter {name}");
    }
    assert!(!rows.is_empty(), "{path:?}: empty catalog");

    for (name, default) in rows {
        writeln!(code, "    ({name:?}, {default:?}),").unwrap();
    }
}

fn registry(directory: &Path) -> String {
    let manifest = directory.join("versions.csv");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let mut csv =
        csv::Reader::from_path(&manifest).unwrap_or_else(|err| panic!("{manifest:?}: {err}"));
    assert!(
        csv.headers().expect("manifest headers").iter().eq(HEADERS),
        "{manifest:?}: invalid headers"
    );
    let mut versions = HashSet::new();
    let mut snapshots = HashSet::new();
    let mut code = String::from("&[\n");
    for record in csv.records() {
        let row = record.unwrap_or_else(|err| panic!("{manifest:?}: {err}"));
        for (column, value) in HEADERS.iter().zip(&row) {
            assert!(
                !value.is_empty() && value.trim() == value && !value.chars().any(char::is_control),
                "{manifest:?}: invalid {column}"
            );
        }
        let version = &row[0];
        assert!(
            version.split('.').count() == 4
                && version.split('.').all(|part| part
                    .parse::<u32>()
                    .is_ok_and(|number| number.to_string() == part)),
            "{manifest:?}: invalid four-part baseline version {version}"
        );
        let platform = &row[2];
        let source = &row[3];
        let snapshot = &row[6];
        assert!(
            versions.insert(version.to_owned()),
            "{manifest:?}: duplicate version {version}"
        );
        assert!(
            snapshot_name_is_safe(snapshot),
            "{manifest:?}: invalid snapshot filename {snapshot:?}"
        );
        assert!(
            snapshots.insert(snapshot.to_ascii_lowercase()),
            "{manifest:?}: duplicate snapshot {snapshot}"
        );
        for index in [5, 7] {
            let digest = &row[index];
            assert!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "{manifest:?}: invalid {} for {version}",
                HEADERS[index]
            );
        }
        writeln!(
            code,
            "Catalog {{ number: {version:?}, source: {source:?}, platform: {platform:?}, defaults: &["
        )
        .unwrap();
        append_defaults(&mut code, &directory.join(snapshot));
        code.push_str("]},\n");
    }
    assert!(!versions.is_empty(), "{manifest:?}: empty manifest");
    code.push_str("]\n");
    code
}

#[cfg(not(test))]
fn main() {
    let code = registry(Path::new("catalogs"));
    let out_dir = std::env::var_os("OUT_DIR").unwrap();
    fs::write(Path::new(&out_dir).join("registry.rs"), code).expect("write catalog registry");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_directory_paths_and_reserved_manifest() {
        for name in [
            "../evil.csv",
            "x/y.csv",
            "/data.csv",
            r"C:\file.csv",
            "C:bad.csv",
            "versions.csv",
            "VERSIONS.csv",
            "foo.rs",
            ".csv",
        ] {
            assert!(!snapshot_name_is_safe(name), "{name}");
        }
        assert!(snapshot_name_is_safe("8.1.4.80-pack24.csv"));
    }

    #[test]
    fn rejects_ambiguous_or_invalid_registrations() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("one.csv"), "NAME,DEFAULT_VALUE\nX,1\n").unwrap();
        let digest = "0".repeat(64);
        let row = format!("8.1.4.1,B1,P,S,p.zip,{digest},one.csv,{digest}");
        let headers = HEADERS.join(",");
        let valid = format!("{headers}\n{row}\n");
        fs::write(root.join("versions.csv"), &valid).unwrap();
        assert!(registry(root).contains("Some(\"1\")"));
        for invalid in [
            format!("{headers}\n"),
            valid.replace("package_sha256", "wrong"),
            valid.replace("8.1.4.1", "8.1.4.01"),
            valid.replace("8.1.4.1", "8.1.4.1 Pack24"),
            valid.replace("8.1.4.1,B1", "8.1.4.1,"),
            valid.replace(&digest, "bad"),
            format!("{valid}{row}\n"),
            format!("{valid}{}\n", row.replace("8.1.4.1", "8.1.4.2")),
            valid.replace("one.csv", "../one.csv"),
        ] {
            fs::write(root.join("versions.csv"), invalid).unwrap();
            assert!(std::panic::catch_unwind(|| registry(root)).is_err());
        }
    }
}
