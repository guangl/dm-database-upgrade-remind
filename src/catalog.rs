/// Each entry identifies one exact vendor build. The embedded snapshot is
/// available even if the executable is copied away from the source tree.
pub struct Catalog {
    pub number: &'static str,
    pub source: &'static str,
    pub defaults: &'static [(&'static str, Option<&'static str>)],
}

pub const CATALOGS: &[Catalog] = &[
    Catalog {
        number: "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24",
        source: "HWarm kylin10_sp1 64 位企业版 8.1.4.80 pack24（20250729），V$DM_INI.DEFAULT_VALUE",
        defaults: include!(concat!(env!("OUT_DIR"), "/8.1.4.80-pack24.rs")),
    },
    Catalog {
        number: "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6",
        source: "HWarm kylin10_sp1 64 位企业版 8.1.4.116 pack6（20250910），V$DM_INI.DEFAULT_VALUE",
        defaults: include!(concat!(env!("OUT_DIR"), "/8.1.4.116-pack6.rs")),
    },
];

pub fn find(number: &str) -> Result<&'static Catalog, String> {
    CATALOGS
        .iter()
        .find(|entry| entry.number == number)
        .ok_or_else(|| format!("未收录版本 {number}。可用 --list-versions 查看内置版本号"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_tables_preserve_each_source_record_in_name_order() {
        for (catalog, source) in CATALOGS.iter().zip([
            include_bytes!("../catalogs/8.1.4.80-pack24.csv").as_slice(),
            include_bytes!("../catalogs/8.1.4.116-pack6.csv").as_slice(),
        ]) {
            let rows: std::collections::BTreeMap<_, _> = csv::Reader::from_reader(source)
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
