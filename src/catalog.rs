/// Each entry identifies one exact vendor build. The embedded snapshot is
/// available even if the executable is copied away from the source tree.
pub struct Catalog {
    pub number: &'static str,
    pub source: &'static str,
    pub csv: &'static str,
}

pub const CATALOGS: &[Catalog] = &[
    Catalog {
        number: "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24",
        source: "HWarm kylin10_sp1 64 位企业版 8.1.4.80 pack24（20250729），V$DM_INI.DEFAULT_VALUE",
        csv: include_str!("../catalogs/8.1.4.80-pack24.csv"),
    },
    Catalog {
        number: "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6",
        source: "HWarm kylin10_sp1 64 位企业版 8.1.4.116 pack6（20250910），V$DM_INI.DEFAULT_VALUE",
        csv: include_str!("../catalogs/8.1.4.116-pack6.csv"),
    },
];

pub fn find(number: &str) -> Result<&'static Catalog, String> {
    CATALOGS
        .iter()
        .find(|entry| entry.number == number)
        .ok_or_else(|| format!("未收录版本 {number}。可用 --list-versions 查看内置版本号"))
}
