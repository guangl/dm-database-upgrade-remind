use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-tests");
        fs::create_dir_all(&root).unwrap();
        let path = loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => break path,
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("cannot create test fixture: {err}"),
            }
        };
        let fixture = Self(path);
        fixture.write(
            "export.csv",
            "PARA_NAME,PARA_VALUE\nEXAMPLE_PARAMETER,from-instance\n",
        );
        fixture
    }

    fn write(&self, name: &str, data: &str) {
        fs::write(self.0.join(name), data).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_dm-upgrade-remind"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

fn fails(output: Output, expected: &str) {
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "failed command printed a partial report"
    );
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(err.contains(expected), "expected {expected:?} in {err:?}");
}

fn listed_versions(fixture: &Fixture) -> (String, String) {
    let listing = success(fixture.run(&["--list-versions"]));
    let versions: Vec<_> = listing.lines().collect();
    assert!(versions.len() >= 2, "{listing:?}");
    assert!(versions.iter().all(|v| !v.is_empty() && v.trim() == *v));
    assert_eq!(
        versions
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        versions.len()
    );
    (versions[0].to_owned(), versions[1].to_owned())
}

#[test]
fn compares_two_listed_versions_offline() {
    let fixture = Fixture::new();
    let (low, high) = listed_versions(&fixture);
    let report = success(fixture.run(&["--low-version", &low, "--high-version", &high]));
    for entry in [
        &low[..],
        &high,
        "低版本默认参数清单",
        "高版本默认参数清单",
        "默认值不同",
    ] {
        assert!(report.contains(entry), "{entry} missing in {report}");
    }
    assert!(!report.contains("实例 CSV 对照"));
}

#[test]
fn adds_export_to_catalog_review() {
    let fixture = Fixture::new();
    let (low, high) = listed_versions(&fixture);
    let report = success(fixture.run(&[
        "--low-version",
        &low,
        "--high-version",
        &high,
        "--instance",
        "export.csv",
    ]));
    for entry in [
        "低版本默认参数清单",
        "高版本默认参数清单",
        "实例 CSV 对照",
        "export.csv",
        "EXAMPLE_PARAMETER",
        "from-instance",
    ] {
        assert!(report.contains(entry), "{entry} missing in {report}");
    }
}

#[test]
fn accepts_an_unlisted_source_with_an_export() {
    let fixture = Fixture::new();
    let (_, high) = listed_versions(&fixture);
    let report = success(fixture.run(&[
        "--low-version",
        "unlisted-build",
        "--high-version",
        &high,
        "--instance",
        "export.csv",
    ]));
    for entry in [
        "unlisted-build",
        "高版本默认参数清单",
        "实例 CSV 对照",
        "export.csv",
        "EXAMPLE_PARAMETER",
        "from-instance",
        "待核实",
    ] {
        assert!(report.contains(entry), "{entry} missing in {report}");
    }
    assert!(!report.contains("低版本默认参数清单"));
}

#[test]
fn rejects_unavailable_catalogs_same_version_and_blank_versions() {
    let fixture = Fixture::new();
    let (low, high) = listed_versions(&fixture);
    fails(
        fixture.run(&["--low-version", "unlisted-build", "--high-version", &high]),
        "unlisted-build",
    );
    fails(
        fixture.run(&[
            "--low-version",
            &low,
            "--high-version",
            "unlisted-build",
            "--instance",
            "export.csv",
        ]),
        "unlisted-build",
    );
    fails(
        fixture.run(&["--low-version", &low, "--high-version", &low]),
        "版本号相同",
    );
    fails(
        fixture.run(&["--low-version", " ", "--high-version", &high]),
        "非空",
    );
    fails(
        fixture.run(&["--low-version", &low, "--high-version", ""]),
        "非空",
    );
}

#[test]
fn enforces_argument_combinations() {
    let fixture = Fixture::new();
    fails(fixture.run(&[]), "--low-version");
    fails(fixture.run(&["--low-version", "version"]), "--high-version");
    fails(fixture.run(&["--high-version", "version"]), "--low-version");
    fails(
        fixture.run(&["--list-versions", "--instance", "export.csv"]),
        "--list-versions",
    );
    fails(
        fixture.run(&["--low-defaults", "low.csv"]),
        "--low-defaults",
    );
}

#[test]
fn rejects_unreadable_and_invalid_instance_exports() {
    let fixture = Fixture::new();
    let (low, high) = listed_versions(&fixture);
    let args = [
        "--low-version",
        &low,
        "--high-version",
        &high,
        "--instance",
        "input.csv",
    ];
    fails(fixture.run(&args), "input.csv");
    fixture.write("input.csv", "UNRECOGNIZED\ninvalid\n");
    fails(fixture.run(&args), "input.csv");
}

#[test]
fn help_describes_the_builtin_catalog_and_optional_instance() {
    let help = success(Fixture::new().run(&["--help"]));
    for flag in [
        "--list-versions",
        "--low-version",
        "--high-version",
        "--instance",
    ] {
        assert!(help.contains(flag));
    }
    assert!(!help.contains("--high-defaults"));
}

#[cfg(unix)]
#[test]
fn reports_output_failure_to_stderr() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::Stdio;

    let fixture = Fixture::new();
    let (writer, reader) = UnixStream::pair().unwrap();
    drop(reader);
    let output = Command::new(env!("CARGO_BIN_EXE_dm-upgrade-remind"))
        .current_dir(&fixture.0)
        .arg("--list-versions")
        .stdout(Stdio::from(OwnedFd::from(writer)))
        .output()
        .unwrap();
    fails(output, "输出失败");
}

#[test]
fn reports_verified_hwarm_pack24_to_pack6_changes() {
    let fixture = Fixture::new();
    let output = success(fixture.run(&[
        "--low-version",
        "V8.1.4.80-Build(2025.07.28-285229)ENT Pack24",
        "--high-version",
        "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6",
    ]));
    let (added, rest) = output
        .split_once("## 仅高版本有")
        .unwrap()
        .1
        .split_once("## 仅低版本有")
        .unwrap();
    let (removed, rest) = rest.split_once("## 默认值不同").unwrap();
    let (changed, unknown) = rest.split_once("## 默认值待核实").unwrap();
    let count_rows = |section: &str| {
        section
            .lines()
            .filter(|line| {
                line.starts_with("| ")
                    && !line.starts_with("| ---")
                    && !line.starts_with("| 参数名 |")
            })
            .count()
    };
    assert_eq!(count_rows(added), 19);
    assert_eq!(count_rows(removed), 3);
    assert_eq!(count_rows(changed), 2);
    assert_eq!(count_rows(unknown), 42);
    assert!(changed.contains("| CAST_DIGIT_MODE | 1 | 0 |"));
    assert!(changed.contains("| CHAR_CHECK_INTEGRATED | 0 | 1 |"));
}

#[test]
fn cli_overrides_configured_report_path_and_appends_to_configured_log() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("settings")).unwrap();
    let (low, high) = listed_versions(&fixture);
    fixture.write("settings/review.toml", &format!(
        "low_version = '{low}'\nhigh_version = '{high}'\noutput = 'configured.md'\nlog_file = 'audit.log'\nlog_level = 'debug'\n"
    ));
    let args = ["--config", "settings/review.toml", "--output", "review.md"];
    for _ in 0..2 {
        assert!(success(fixture.run(&args)).is_empty());
    }
    assert!(!fixture.0.join("settings/configured.md").exists());
    let report = fs::read_to_string(fixture.0.join("review.md")).unwrap();
    assert!(report.starts_with("# 达梦"));
    assert!(report.contains("| CAST_DIGIT_MODE | 1 | 0 |"));
    let audit = fs::read_to_string(fixture.0.join("settings/audit.log")).unwrap();
    assert_eq!(audit.matches("开始升级评审").count(), 2);
    assert_eq!(audit.matches("报告已写入").count(), 2);
    assert!(audit.contains("DEBUG"));
    assert!(!report.contains("DEBUG"));
}

#[test]
fn default_config_launches_review_and_logs_failures_without_overwriting_report() {
    let fixture = Fixture::new();
    fixture.write(
        "dm-upgrade-remind.toml",
        include_str!("../config.example.toml"),
    );
    assert!(success(fixture.run(&[])).contains("默认值不同"));
    fixture.write("report.md", "之前的评审结果");
    fails(
        fixture.run(&[
            "--high-version",
            "不存在的版本",
            "--output",
            "report.md",
            "--log-file",
            "review.log",
        ]),
        "不存在的版本",
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("report.md")).unwrap(),
        "之前的评审结果"
    );
    let log = fs::read_to_string(fixture.0.join("review.log")).unwrap();
    assert!(log.contains("ERROR") && log.contains("不存在的版本"));
}

#[test]
fn rejects_config_and_instance_destinations_before_opening_log() {
    let fixture = Fixture::new();
    let sample = include_str!("../config.example.toml");
    fixture.write("dm-upgrade-remind.toml", sample);
    let original = fs::read(fixture.0.join("export.csv")).unwrap();
    for (switch, destination) in [
        ("--log-file", "export.csv"),
        ("--output", "./dm-upgrade-remind.toml"),
    ] {
        let result = fixture.run(&["--instance", "export.csv", switch, destination]);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
    assert_eq!(fs::read(fixture.0.join("export.csv")).unwrap(), original);
    assert_eq!(
        fs::read_to_string(fixture.0.join("dm-upgrade-remind.toml")).unwrap(),
        sample
    );
}

#[test]
fn plugin_discovery_is_offline_and_independent_of_review_settings() {
    let fixture = Fixture::new();
    fixture.write("dm-upgrade-remind.toml", "broken = [");
    let response = success(fixture.run(&["--dameng-plugin-info"]));
    let metadata: toml::Table = toml::from_str(&response).unwrap();
    assert_eq!(metadata["api_version"].as_integer(), Some(1));
    assert_eq!(metadata["id"].as_str(), Some("dm-upgrade-remind"));
    assert_eq!(metadata["name"].as_str(), Some("达梦数据库升级参数评审"));
    assert_eq!(
        metadata["description"].as_str(),
        Some(env!("CARGO_PKG_DESCRIPTION"))
    );
    assert_eq!(
        metadata["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    fails(
        fixture.run(&["--dameng-plugin-info", "--output", "report.md"]),
        "--dameng-plugin-info",
    );
    assert!(!fixture.0.join("report.md").exists());
}
