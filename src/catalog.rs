pub const PACK24: &str = "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24";
pub const PACK6: &str = "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6";

/// Each entry identifies one exact vendor build. The embedded snapshot is
/// available even if the executable is copied away from the source tree.
pub struct Catalog {
    pub number: &'static str,
    pub source: &'static str,
    pub platform: &'static str,
    pub defaults: &'static [(&'static str, Option<&'static str>)],
}

pub const CATALOGS: &[Catalog] = include!(concat!(env!("OUT_DIR"), "/registry.rs"));

pub fn find(number: &str) -> Result<&'static Catalog, String> {
    CATALOGS
        .iter()
        .find(|entry| entry.number == number)
        .ok_or_else(|| format!("未收录版本 {number}。可用 --list-versions 查看内置版本号"))
}

#[cfg(test)]
#[path = "../build.rs"]
mod build_script;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_tables_preserve_every_indexed_source_in_order() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("catalogs");
        let mut index = csv::Reader::from_path(directory.join("versions.csv")).unwrap();
        let records: Vec<_> = index.records().collect::<Result<_, _>>().unwrap();
        assert_eq!(CATALOGS.len(), records.len());
        for (catalog, record) in CATALOGS.iter().zip(records) {
            assert_eq!(catalog.number, &record[0]);
            assert_eq!(catalog.source, &record[3]);
            let rows: std::collections::BTreeMap<_, _> =
                csv::Reader::from_path(directory.join(&record[6]))
                    .unwrap()
                    .records()
                    .map(|record| {
                        let record = record.unwrap();
                        (
                            record[0].to_owned(),
                            (!record[1].is_empty()).then(|| record[1].to_owned()),
                        )
                    })
                    .collect();
            assert!(
                rows.iter()
                    .map(|(k, v)| (k.as_str(), v.as_deref()))
                    .eq(catalog.defaults.iter().copied())
            );
        }
    }
}
