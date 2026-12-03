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

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dm-database-upgrade-remind"));
        cmd.current_dir(&self.0)
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("PATH", self.0.join("bin"))
            .env_remove("DM_PLUGIN_DATA_DIR")
            .env_remove("DM_PLUGIN_CONFIG_DIR")
            .env_remove("DAMENG_CLI_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME");
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }
}

#[test]
fn instance_bundle_compares_without_import_and_preserves_inputs() {
    let f = Fixture::new();
    let (low, _) = listed_versions(&f);
    let bundle = format!(
        "DM-UPGRADE-INSTANCE 1\n{low}\n4\nNAME,PARA_VALUE,FILE_VALUE\nCAST_DIGIT_MODE,0,0\nCHAR_CHECK_INTEGRATED,0,1\nADAPTIVE_NPLN_FLAG,9,9\nUNKNOWN,,\n"
    );
    f.write("prod.dmbundle", &bundle);
    f.write(
        "profile.toml",
        "low_version='unused'\ninstance='absent.csv'\n",
    );
    let args = ["compare", "--from", "prod.dmbundle", "--to", "8.1.4.116"];
    let report = success(f.run(&[args.as_slice(), &["-c", "profile.toml"]].concat()));
    assert!(
        report.contains("| CAST_DIGIT_MODE | 1 | 0 | 0 | 0 | 运行值、文件值均与目标默认值一致 |")
    );
    let focus = report.split_once("## 实例 CSV 对照 · 关注项").unwrap().1;
    let (open, closed) = focus
        .split_once("<details><summary>与目标一致（1 项）")
        .unwrap();
    assert!(open.find("CHAR_CHECK_INTEGRATED").unwrap() < open.find("ADAPTIVE_NPLN_FLAG").unwrap());
    assert!(open.contains("运行值与文件值不同，运行值与目标默认值不同"));
    assert!(open.contains("缺少运行值，缺少文件值，目标清单无此项"));
    assert!(!open.contains("CAST_DIGIT_MODE"));
    assert!(closed.contains("CAST_DIGIT_MODE"));

    f.write(
        "profile.toml",
        "from='prod.dmbundle'\nhigh_version='8.1.4.116'\n",
    );
    assert_eq!(success(f.run(&["compare", "-c", "profile.toml"])), report);
    assert!(
        !success(f.run(&["compare", "8.1.4.80", "-c", "profile.toml"])).contains("实例 CSV 对照")
    );
    fails(
        f.run(&[args.as_slice(), &["-o", "prod.dmbundle"]].concat()),
        "路径冲突",
    );
    assert_eq!(
        fs::read_to_string(f.0.join("prod.dmbundle")).unwrap(),
        bundle
    );
    for extra in [
        "8.1.4.80",
        "--instance=export.csv",
        "--low-version=8.1.4.80",
    ] {
        assert_eq!(
            f.run(&[args.as_slice(), &[extra]].concat()).status.code(),
            Some(2)
        );
    }
    fails(f.run(&["import", "--bundle", "prod.dmbundle"]), "格式版本");
    for (from, to, error) in [
        ("INSTANCE 1", "DEFAULTS 1", "格式版本"),
        (low.as_str(), "8.1.4", "基线"),
        ("\n4\n", "\n?\n", "记录数无效"),
        ("\n4\n", "\n5\n", "记录数不符"),
        ("FILE_VALUE", "DEFAULT_VALUE", "FILE_VALUE"),
    ] {
        f.write("prod.dmbundle", &bundle.replace(from, to));
        fails(f.run(&args), error);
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
fn legacy_pack_numbers_resolve_to_the_same_baseline() {
    let f = Fixture::new();
    let (low, high) = listed_versions(&f);
    let exact = success(f.run(&["compare", &low, &high]));
    assert_eq!(success(f.run(&["compare", "8.1.4.80", "8.1.4.116"])), exact);
    f.write(
        "short.toml",
        "low_version = 'v8.1.4.080'\nhigh_version = '8.1.4.116'\n",
    );
    assert_eq!(success(f.run(&["--config", "short.toml"])), exact);
    fails(f.run(&["compare", "8.1.4.80", &low]), "版本号相同");
    fails(f.run(&["compare", "8.1.4.8", &high]), "未收录版本 8.1.4.8");
    let other_pack = "V8.1.4.116-Build(2025.09.09-292243)ENT Pack7";
    assert!(success(f.run(&["add", other_pack])).contains("重复"));
    assert_eq!(success(f.run(&["compare", &low, other_pack])), exact);
    assert_eq!(
        success(f.run(&["list"])),
        success(f.run(&["--list-versions"]))
    );
    fails(f.run(&["compare", &high, other_pack]), "版本号相同");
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
        "V8.1.4.70-Build(2025.06.01-123)ENT",
        "--high-version",
        &high,
        "--instance",
        "export.csv",
    ]));
    for entry in [
        "8.1.4.70",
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
fn reports_unix_broken_pipe_status_without_diagnostics() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::Stdio;

    let fixture = Fixture::new();
    for args in [
        vec!["--list-versions"],
        vec!["--completions", "bash"],
        vec!["--help"],
        vec!["--version"],
    ] {
        let (writer, reader) = UnixStream::pair().unwrap();
        drop(reader);
        let output = fixture
            .command()
            .args(args)
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(141));
        assert!(output.stderr.is_empty());
    }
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
    assert!(output.contains(
        "默认值变化 2 项，仅目标清单有 19 项，仅源清单有 3 项，默认值待核实 42 项，全部为两侧缺值。"
    ));
    let (_, details) = output.split_once("## 默认值不同").unwrap();
    let (changed, rest) = details.split_once("## 版本与来源").unwrap();
    let (_, rest) = rest.split_once("## 仅目标清单有").unwrap();
    let (added, rest) = rest.split_once("## 仅源清单有").unwrap();
    let (removed, unknown) = rest.split_once("## 默认值待核实").unwrap();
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
    assert!(unknown.starts_with(" · 两侧缺值\n"));
    assert!(!unknown.contains("单侧缺值"));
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
        "dm-database-upgrade-remind.toml",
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
    fixture.write("dm-database-upgrade-remind.toml", sample);
    let original = fs::read(fixture.0.join("export.csv")).unwrap();
    for (switch, destination) in [
        ("--log-file", "export.csv"),
        ("--output", "./dm-database-upgrade-remind.toml"),
    ] {
        let result = fixture.run(&["--instance", "export.csv", switch, destination]);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
    assert_eq!(fs::read(fixture.0.join("export.csv")).unwrap(), original);
    assert_eq!(
        fs::read_to_string(fixture.0.join("dm-database-upgrade-remind.toml")).unwrap(),
        sample
    );
}

#[test]
fn plugin_discovery_is_offline_and_independent_of_review_settings() {
    let fixture = Fixture::new();
    fixture.write("dm-database-upgrade-remind.toml", "broken = [");
    let response = success(fixture.run(&["--dameng-plugin-info"]));
    let metadata: toml::Table = toml::from_str(&response).unwrap();
    assert_eq!(metadata["api_version"].as_integer(), Some(1));
    assert_eq!(
        metadata["id"].as_str(),
        Some("@guangl/dm-database-upgrade-remind")
    );
    assert_eq!(metadata["name"].as_str(), Some(env!("CARGO_PKG_NAME")));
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

#[test]
fn config_precedence_protects_the_selected_file_and_resolves_paths_next_to_it() {
    let fixture = Fixture::new();
    let base = fixture.0.join("xdg");
    let global = base.join("dm-cli");
    fs::create_dir_all(&global).unwrap();
    let global_config = global.join("dm-database-upgrade-remind.toml");
    let sample = include_str!("../config.example.toml");
    fs::write(&global_config, format!("{sample}\noutput = 'global.md'")).unwrap();
    let run = |args: &[&str]| {
        fixture
            .command()
            .env("XDG_CONFIG_HOME", &base)
            .args(args)
            .output()
            .unwrap()
    };
    success(run(&[]));
    assert!(global.join("global.md").is_file());
    for key in ["--output", "--log-file"] {
        fails(run(&[key, global_config.to_str().unwrap()]), "路径冲突");
    }
    fixture.write(
        "dm-database-upgrade-remind.toml",
        &format!("{sample}\noutput = 'local.md'"),
    );
    success(run(&[]));
    assert!(fixture.0.join("local.md").is_file());
    fixture.write(
        "explicit.toml",
        &format!("{sample}\noutput = 'explicit.md'"),
    );
    success(run(&["--config", "explicit.toml"]));
    assert!(fixture.0.join("explicit.md").is_file());
    fails(run(&["--config", "missing.toml"]), "missing.toml");
    fixture.write("dm-database-upgrade-remind.toml", "invalid[");
    fails(run(&[]), "dm-database-upgrade-remind.toml");
}

#[test]
fn selects_legacy_manager_config_only_when_new_manager_config_is_absent() {
    let fixture = Fixture::new();
    let legacy = fixture.0.join(".config/dameng_cli");
    let current = fixture.0.join(".config/dm-cli");
    fs::create_dir_all(&legacy).unwrap();
    fs::create_dir_all(&current).unwrap();
    let sample = include_str!("../config.example.toml");
    fs::write(legacy.join("config.toml"), "").unwrap();
    fs::write(legacy.join("dm-database-upgrade-remind.toml"), sample).unwrap();
    assert!(success(fixture.run(&[])).contains("默认值不同"));
    fs::write(current.join("config.toml"), "").unwrap();
    fails(fixture.run(&[]), "--low-version");
    fs::write(current.join("dm-database-upgrade-remind.toml"), sample).unwrap();
    assert!(success(fixture.run(&[])).contains("默认值不同"));
}

#[test]
fn explicit_manager_home_wins_and_regular_reviews_do_not_install_a_database() {
    let fixture = Fixture::new();
    let root = fixture.0.join("selected");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("dm-database-upgrade-remind.toml"),
        include_str!("../config.example.toml"),
    )
    .unwrap();
    let run = |args: &[&str]| {
        fixture
            .command()
            .env("DAMENG_CLI_HOME", "selected")
            .env("XDG_DATA_HOME", fixture.0.join("ignored"))
            .args(args)
            .output()
            .unwrap()
    };
    for args in [&[][..], &["--list-versions"], &["--dameng-plugin-info"]] {
        success(run(args));
        assert!(!root.join("dm-upgrade-remind").exists());
    }
    let expected = root.join("@guangl/dm-database-upgrade-remind/versions.duckdb");
    let installed = success(run(&["--install-data"]));
    assert!(
        std::fs::canonicalize(installed.trim_end()).unwrap() == expected.canonicalize().unwrap()
    );
    assert_eq!(
        fs::read(expected).unwrap(),
        include_bytes!("../catalogs/versions.duckdb").as_slice()
    );
    assert!(!fixture.0.join("ignored").exists());
}

#[test]
fn installs_to_xdg_idempotently_without_overwriting_different_content() {
    let fixture = Fixture::new();
    let xdg = fixture.0.join("share");
    let run = |args: &[&str]| {
        fixture
            .command()
            .env("XDG_DATA_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };
    let db = xdg.join("dm-cli/data/@guangl/dm-database-upgrade-remind/versions.duckdb");
    for _ in 0..2 {
        let out = success(run(&["--install-data"]));
        assert_eq!(PathBuf::from(out.trim_end()), db);
        assert_eq!(
            fs::read(&db).unwrap(),
            include_bytes!("../catalogs/versions.duckdb").as_slice()
        );
    }
    fs::write(&db, "user data").unwrap();
    fails(run(&["--install-data"]), "目标已存在");
    assert_eq!(fs::read(&db).unwrap(), b"user data");
    fails(
        run(&["--install-data", "--list-versions"]),
        "--install-data",
    );
}

#[test]
fn empty_override_is_rejected_and_relative_xdg_uses_home_fallback() {
    let fixture = Fixture::new();
    fails(
        fixture
            .command()
            .env("DAMENG_CLI_HOME", "")
            .arg("--install-data")
            .output()
            .unwrap(),
        "DAMENG_CLI_HOME",
    );
    let out = success(
        fixture
            .command()
            .env("XDG_DATA_HOME", "relative")
            .arg("--install-data")
            .output()
            .unwrap(),
    );
    assert_eq!(
        PathBuf::from(out.trim_end()),
        fixture
            .0
            .join(".local/share/dm-cli/data/@guangl/dm-database-upgrade-remind/versions.duckdb")
    );
    fails(
        fixture
            .command()
            .env_remove("HOME")
            .env_remove("USERPROFILE")
            .arg("--install-data")
            .output()
            .unwrap(),
        "数据目录",
    );
    fails(
        fixture
            .command()
            .env_remove("HOME")
            .env_remove("USERPROFILE")
            .output()
            .unwrap(),
        "--low-version",
    );
}

#[cfg(unix)]
#[test]
fn data_installer_uses_the_manager_protocol_and_propagates_manager_errors() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let bin = fixture.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let dm_cli = bin.join("dm-cli");
    let script = |body: &str| {
        fs::write(&dm_cli, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&dm_cli, fs::Permissions::from_mode(0o755)).unwrap();
    };
    script(
        r#"test "$*" = 'config --path data' || exit 3
printf '%s\n' "$HOME/custom data""#,
    );
    let path = success(fixture.run(&["--install-data"]));
    let expected = fixture
        .0
        .join("custom data/@guangl/dm-database-upgrade-remind/versions.duckdb");
    assert_eq!(PathBuf::from(path.trim_end()), expected);
    assert!(expected.is_file());
    script("echo 'manager config invalid' >&2; exit 1");
    fails(fixture.run(&["--install-data"]), "manager config invalid");
    let (low, high) = listed_versions(&fixture);
    success(fixture.run(&["--low-version", &low, "--high-version", &high]));
    for body in ["echo relative", "printf '/absolute\n/extra\n'"] {
        script(body);
        fails(fixture.run(&["--install-data"]), "绝对路径");
    }
}

#[test]
fn concurrent_installers_publish_one_complete_snapshot() {
    use std::process::Stdio;
    let fixture = Fixture::new();
    let processes: Vec<_> = (0..4)
        .map(|_| {
            fixture
                .command()
                .arg("--install-data")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for process in processes {
        success(process.wait_with_output().unwrap());
    }
    let parent = fixture
        .0
        .join(".local/share/dm-cli/data/@guangl/dm-database-upgrade-remind");
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
    assert_eq!(
        fs::read(parent.join("versions.duckdb")).unwrap(),
        include_bytes!("../catalogs/versions.duckdb").as_slice()
    );
}

fn with_pipe(fixture: &Fixture, args: &[&str], csv: &[u8]) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = fixture
        .command()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(csv).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn pipes_respect_config_precedence_and_keep_diagnostics_separate() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("settings")).unwrap();
    let sample = include_str!("../config.example.toml");
    fixture.write(
        "settings/review.toml",
        &format!("{sample}\ninstance = '-'\noutput = '-'\n"),
    );
    let args = ["--config", "settings/review.toml", "--log-level", "debug"];
    let csv = b"NAME,VALUE\nFROM_PIPE,123\n";
    let output = with_pipe(&fixture, &args, csv);
    assert!(output.status.success());
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("FROM_PIPE") && report.contains("标准输入"));
    assert!(!report.contains("DEBUG"));
    assert!(String::from_utf8(output.stderr).unwrap().contains("DEBUG"));
    assert!(!fixture.0.join("settings/-").exists());

    fixture.write(
        "settings/review.toml",
        &format!("{sample}\ninstance = 'missing.csv'\noutput = 'saved.md'\n"),
    );
    let args = [
        "--config",
        "settings/review.toml",
        "--instance",
        "-",
        "--output",
        "-",
    ];
    assert!(success(with_pipe(&fixture, &args, csv)).contains("FROM_PIPE"));
    let error = with_pipe(&fixture, &args, b"NAME,VALUE\n");
    assert_eq!(error.status.code(), Some(1));
    fails(error, "标准输入");
    assert!(!fixture.0.join("settings/saved.md").exists());
}

#[cfg(unix)]
#[test]
fn detects_piped_csv_when_no_instance_is_selected() {
    let fixture = Fixture::new();
    fixture.write(
        "dm-database-upgrade-remind.toml",
        include_str!("../config.example.toml"),
    );
    assert!(success(with_pipe(&fixture, &[], b"NAME,X\nPIPE_INPUT,x")).contains("PIPE_INPUT"));
    // An empty CSV pipe would fail if the CLI ignored the explicit file.
    assert!(
        success(with_pipe(&fixture, &["--instance", "export.csv"], b""))
            .contains("EXAMPLE_PARAMETER")
    );
}

#[test]
fn protects_a_redirected_input_file() {
    let fixture = Fixture::new();
    let path = fixture.0.join("export.csv");
    let original = fs::read(&path).unwrap();
    for flag in ["--log-file", "--output"] {
        let result = fixture
            .command()
            .args(["--instance", "-", flag, "export.csv"])
            .stdin(fs::File::open(&path).unwrap())
            .output()
            .unwrap();
        fails(result, "标准输入路径冲突");
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn reports_usage_status_and_emits_standalone_completions() {
    let fixture = Fixture::new();
    for args in [
        vec![],
        vec!["--bad-option"],
        vec!["--completions", "fish"],
        vec!["--completions", "bash", "--list-versions"],
    ] {
        let output = fixture.run(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    }
    fixture.write("dm-database-upgrade-remind.toml", "broken [");
    let help = success(fixture.run(&["--help"]));
    for shell in ["bash", "zsh"] {
        let script = success(fixture.run(&["--completions", shell]));
        for option in help
            .split_whitespace()
            .filter(|word| word.starts_with("--"))
        {
            assert!(
                script.contains(option.trim_end_matches(']')),
                "{shell} missing {option}"
            );
        }
    }
}

#[test]
fn manually_recorded_builds_are_ordered_and_deduplicated_across_runs() {
    let f = Fixture::new();
    let (_, built_in) = listed_versions(&f);
    let original = success(f.run(&["--list-versions"]));
    let record = |v: &str| success(f.run(&["--record-version", v]));
    assert!(record(&built_in.to_lowercase()).contains("重复"));
    let newer = "8.1.4.120";
    let legacy = "V8.1.4.120-Build(2026.01.01-9)ENT Pack2";
    assert!(record(legacy).contains(&format!("新版：{built_in} → {newer}")));
    assert!(record("8.1.4.99").contains(&format!("当前最高：{newer}")));
    for alias in [
        newer,
        "v8.1.4.0120",
        " V8.1.4.0120-Build(2026.02.01-10)STD Pack10 ",
        "V8.1.4.120-Build(2026.01.01-9)ENT",
    ] {
        assert!(record(alias).contains("重复"), "{alias}");
    }
    let known = success(f.run(&["--list-known-versions"]));
    let mut expected = original.lines().collect::<Vec<_>>();
    expected.extend(["8.1.4.99", newer]);
    expected.sort_by_cached_key(|v| {
        v.split('.')
            .map(|part| part.parse::<u32>().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(known.lines().collect::<Vec<_>>(), expected);
    assert_eq!(success(f.run(&["--list-versions"])), original);
    for number in [
        "8.1.4",
        "V8.1.4.116-Build(2026.02.30-10)ENT",
        "V8.1.4.116-Build(2026.01.01-10)ENT Pack",
        "V8.1.4.116-Build(2026.01.01-10)ENT\nPack7",
    ] {
        let out = f.run(&["--record-version", number]);
        assert_eq!(out.status.code(), Some(2));
        fails(out, "基线");
    }
    assert_eq!(success(f.run(&["--list-known-versions"])), known);
}

#[test]
fn concurrent_registrations_only_report_one_new_build() {
    use std::process::Stdio;
    let f = Fixture::new();
    let number = "V8.1.4.117-Build(2026.01.01-1)ENT Pack1";
    let mut children = Vec::new();
    for _ in 0..8 {
        children.push(
            f.command()
                .args(["--record-version", number])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    let messages: Vec<_> = children
        .into_iter()
        .map(|c| success(c.wait_with_output().unwrap()))
        .collect();
    assert_eq!(messages.iter().filter(|s| s.starts_with("新版")).count(), 1);
    assert_eq!(messages.iter().filter(|s| s.contains("重复")).count(), 7);
    let list = success(f.run(&["--list-known-versions"]));
    assert_eq!(list.lines().filter(|&v| v == "8.1.4.117").count(), 1);
}

#[test]
fn corrupt_manual_history_is_preserved() {
    let f = Fixture::new();
    let path = f.0.join("dm-upgrade-remind/manual-versions.txt");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "broken\n").unwrap();
    let result = f
        .command()
        .env("DAMENG_CLI_HOME", &f.0)
        .args(["--record-version", "V8.1.4.117-Build(2026.10.01-1)ENT"])
        .output()
        .unwrap();
    fails(result, "版本记录无效");
    assert_eq!(fs::read_to_string(path).unwrap(), "broken\n");
}

#[test]
fn source_counts_gate_import_and_upgrade_existing_unverified_snapshots() {
    let f = Fixture::new();
    let (low, _) = listed_versions(&f);
    let new = "8.1.4.120";
    let detail = || success(f.run(&["list", "--details"]));
    let import = |counts: &str| f.run(&["import", new, "defaults.csv", "--source-counts", counts]);
    f.write(
        "defaults.csv",
        "NAME,DEFAULT_VALUE\nTEST_NULL,\nCAST_DIGIT_MODE,0\n",
    );
    success(f.run(&["add", new]));
    assert!(detail().lines().any(|line| line.starts_with(new)
        && line.ends_with(&format!(
            "dm-database-upgrade-remind import '{new}' defaults.csv"
        ))));
    for counts in ["830,830,42", "2,1,1", "2,2,0"] {
        fails(import(counts), "采集统计不匹配");
        assert!(detail().contains(&format!("{new}\t仅登记 · 缺清单")));
    }
    for counts in ["2,2", "2,2,1,0", "2,?,1"] {
        assert_eq!(import(counts).status.code(), Some(2));
    }
    let raw = success(f.run(&["import", new, "defaults.csv"]));
    assert!(raw.contains("2 项默认参数（唯一参数名 2，NULL 1）"));
    assert!(raw.contains("清单完整性未核实"));
    assert!(
        detail()
            .lines()
            .any(|line| line.starts_with(new) && line.ends_with("可比较"))
    );
    assert_eq!(
        success(f.run(&["compare", "8.1.4.80", "8.1.4.120"])),
        success(f.run(&["compare", &low, new]))
    );
    let listing = detail();
    assert!(listing.contains(&format!("{low}\t内置清单\t830\tHWarm")));
    assert!(listing.contains(&format!("{new}\t已导入\t2\t—\t清单完整性未核实")));
    let report = |a: &str, b: &str| success(f.run(&["compare", a, b]));
    assert!(report(&low, new).contains("目标清单（2 项）：清单完整性未核实"));
    assert!(report(new, &low).contains("源清单（2 项）：清单完整性未核实"));
    assert!(success(import("2,2,1")).contains("已核对采集统计"));
    assert!(success(import("2,2,1")).contains("已有相同清单"));
    assert!(success(f.run(&["import", new, "defaults.csv"])).contains("已核对采集统计"));
    fails(import("2,2,2"), "采集统计不匹配");
    assert!(detail().contains(&format!("{new}\t已导入\t2\t—\t已核对采集统计")));
    assert!(!report(&low, new).contains("清单完整性未核实"));
}

#[test]
fn retries_verified_import_after_the_counts_file_could_not_be_written() {
    let f = Fixture::new();
    let build = "8.1.4.120";
    let data = f.0.join("data");
    let snapshots = data.join("defaults");
    let counts = snapshots.join(format!("{build}.counts"));
    let snapshot = snapshots.join(format!("{build}.csv"));
    fs::create_dir_all(&counts).unwrap();
    f.write("input.csv", "NAME,DEFAULT_VALUE\nA,1\nB,\n");
    let import = || {
        f.command()
            .env("DM_PLUGIN_DATA_DIR", &data)
            .args(["import", build, "input.csv", "--source-counts", "2,2,1"])
            .output()
            .unwrap()
    };

    fails(import(), &counts.display().to_string());
    let saved = fs::read(&snapshot).unwrap();
    fs::remove_dir(&counts).unwrap();
    let receipt = success(import());
    assert!(receipt.contains("已有相同清单") && receipt.contains("已核对采集统计"));
    assert_eq!(fs::read(snapshot).unwrap(), saved);
    assert_eq!(fs::read_to_string(counts).unwrap(), "2,2,1\n");
}

#[test]
fn importing_a_baseline_verifies_the_existing_pack_snapshot() {
    let f = Fixture::new();
    let data = f.0.join("data");
    let snapshots = data.join("defaults");
    fs::create_dir_all(&snapshots).unwrap();
    let legacy = snapshots.join("V8.1.4.120-Build(2026.10.12-99)ENT Pack9.csv");
    let csv = "NAME,DEFAULT_VALUE\nCAST_DIGIT_MODE,7\n";
    fs::write(&legacy, csv).unwrap();
    f.write("input.csv", csv);
    let run = |args: &[&str]| {
        success(
            f.command()
                .env("DM_PLUGIN_DATA_DIR", &data)
                .args(args)
                .output()
                .unwrap(),
        )
    };
    assert!(run(&["list", "--details"]).contains("8.1.4.120\t已导入\t1\t—\t清单完整性未核实"));
    run(&[
        "import",
        "8.1.4.120",
        "input.csv",
        "--source-counts",
        "1,1,0",
    ]);
    let details = run(&["list", "--details"]);
    assert!(details.contains("8.1.4.120\t已导入\t1\t—\t已核对采集统计"));
    assert_eq!(
        details
            .lines()
            .filter(|line| line.starts_with("8.1.4.120\t"))
            .count(),
        1
    );
    let report = run(&[
        "compare",
        "8.1.4.80",
        "V8.1.4.120-Build(2026.10.12-99)ENT Pack1",
    ]);
    assert!(report.contains("| CAST_DIGIT_MODE | 1 | 7 |"));
    assert_eq!(fs::read_to_string(legacy).unwrap(), csv);
}

#[test]
fn malformed_source_build_with_instance_preserves_previous_report() {
    let f = Fixture::new();
    let (_, high) = listed_versions(&f);
    f.write("review.md", "previous");
    let result = f.run(&[
        "compare",
        "typo",
        &high,
        "-i",
        "export.csv",
        "-o",
        "review.md",
    ]);
    assert_eq!(result.status.code(), Some(2));
    fails(result, "基线");
    assert_eq!(
        fs::read_to_string(f.0.join("review.md")).unwrap(),
        "previous"
    );
}

#[test]
fn imports_persistent_defaults_and_compares_both_directions() {
    let f = Fixture::new();
    let (low, _) = listed_versions(&f);
    let new = "V8.1.4.120-Build(2026.10.12-99)ENT Pack2";
    let alias = "v8.1.4.120-build(2026.10.12-099)ent pack09";
    f.write("one.csv", "\u{feff}PARA_NAME,DEFAULT_VALUE\r\nCAST_DIGIT_MODE,7\r\nTEST_NULL,\r\nTEST_TEXT,\" hello,world \"\r\n");
    let import = |v: &str, path: &str| f.run(&["--import-defaults", v, path]);
    assert!(success(import(new, "one.csv")).contains("3 项"));
    fs::remove_file(f.0.join("one.csv")).unwrap();
    assert!(success(f.run(&["--record-version", alias])).contains("重复"));
    f.write(
        "two.csv",
        "NAME,DEFAULT_VALUE\nTEST_TEXT,\" hello,world \"\nTEST_NULL,\nCAST_DIGIT_MODE,7\n",
    );
    assert!(success(import(alias, "two.csv")).contains("相同清单"));
    f.write("bad.csv", "NAME,DEFAULT_VALUE\nCAST_DIGIT_MODE,9\n");
    fails(import(alias, "bad.csv"), "不同");
    let report = success(f.run(&["--low-version", &low, "--high-version", alias]));
    assert!(report.contains("| CAST_DIGIT_MODE | 1 | 7 |"));
    assert!(report.contains("| TEST_NULL | 待核实 |"));
    assert!(report.contains("&nbsp;hello,world&nbsp;"));
    let reverse = success(f.run(&["--low-version", new, "--high-version", &low]));
    assert!(reverse.contains("| CAST_DIGIT_MODE | 7 | 1 |"));
    fails(
        f.run(&["--low-version", new, "--high-version", alias]),
        "相同",
    );
    fails(import(new, "export.csv"), "DEFAULT_VALUE");
    fails(import(&low, "two.csv"), "不同");
    let origin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("catalogs/8.1.4.80-pack24.csv");
    assert!(success(import(&low, origin.to_str().unwrap())).contains("相同清单"));
}

#[test]
fn invalid_default_exports_leave_registered_build_without_a_snapshot() {
    let f = Fixture::new();
    let (low, _) = listed_versions(&f);
    let new = "V8.1.4.120-Build(2026.10.12-99)ENT Pack2";
    success(f.run(&["--record-version", new]));
    for (csv, error) in [
        ("PARA_NAME,PARA_VALUE\nA,1\n", "DEFAULT_VALUE"),
        ("NAME,DEFAULT_VALUE\nA,1\na,2\n", "重复"),
        ("NAME,DEFAULT_VALUE\na/b,1\n", "无效"),
        ("NAME,DEFAULT_VALUE\n", "记录"),
    ] {
        f.write("defaults.csv", csv);
        fails(f.run(&["--import-defaults", new, "defaults.csv"]), error);
        fails(
            f.run(&["--low-version", &low, "--high-version", new]),
            "未收录",
        );
    }
    f.write("defaults.csv", "NAME,DEFAULT_VALUE\nA,001\n");
    let input = fs::File::open(f.0.join("defaults.csv")).unwrap();
    assert!(
        success(
            f.command()
                .args(["--import-defaults", new, "-"])
                .stdin(input)
                .output()
                .unwrap()
        )
        .contains("已导入")
    );
}

#[test]
fn imports_lossless_bundles_and_rejects_inconsistent_metadata_without_writes() {
    let f = Fixture::new();
    let build = "V8.1.4.120-Build(2026.10.12-99)ENT Pack0";
    let bundle = format!(
        "DM-UPGRADE-DEFAULTS 1\n{build}\n3,3,1\nNAME,DEFAULT_VALUE,IS_NULL\nCAST_DIGIT_MODE,,0\nTEST_NULL,,1\nTEST_COMMA,\"a,b\",0\n"
    );
    let import = || f.run(&["import", "--bundle", "bundle"]);
    for (from, to, error) in [
        ("DEFAULTS 1", "DEFAULTS 2", "格式版本"),
        ("3,3,1", "3,3,0", "采集统计不匹配"),
        ("3,3,1", "bad", "统计格式"),
        (build, "8.1.4", "基线"),
        (",IS_NULL", ",OTHER", "三列"),
        ("TEST_NULL,,1", "TEST_NULL,x,1", "IS_NULL"),
        ("TEST_NULL,,1", "TEST_NULL,,2", "IS_NULL"),
    ] {
        f.write("bundle", &bundle.replace(from, to));
        fails(import(), error);
        assert!(!success(f.run(&["list"])).contains("8.1.4.120"));
    }
    f.write("bundle", &bundle);
    assert!(success(import()).contains("已核对采集统计"));
    assert!(success(import()).contains("已有相同清单"));
    let report = success(f.run(&["compare", "8.1.4.80", build]));
    let changed = report
        .split_once("## 默认值不同")
        .unwrap()
        .1
        .split("##")
        .next()
        .unwrap();
    assert!(changed.contains("| CAST_DIGIT_MODE | 1 |"));
    assert!(report.contains("| TEST_NULL | 待核实 |"));
    assert!(report.contains("| TEST_COMMA | a,b |"));
    for args in [
        vec!["import", "--bundle", "bundle", build],
        vec!["import", "--bundle", "bundle", "--source-counts", "3,3,1"],
        vec!["import"],
    ] {
        assert_eq!(f.run(&args).status.code(), Some(2));
    }
}

#[test]
fn command_runs_the_full_import_and_review_workflow() {
    let f = Fixture::new();
    let run = |args: &[&str]| f.run(args);
    let (low, _) = listed_versions(&f);
    let new = "V8.1.4.120-Build(2026.10.12-99)ENT Pack2";
    f.write(
        "default values.csv",
        "NAME,DEFAULT_VALUE\nCAST_DIGIT_MODE,7\n",
    );
    let help = success(run(&["help", "import"]));
    assert!(help.contains("dm-database-upgrade-remind import [OPTIONS] [BUILD] [CSV]"));
    assert!(help.contains("--bundle <FILE>"));
    assert!(success(run(&["add", new])).contains("新版"));
    assert!(success(run(&["import", new, "default values.csv"])).contains("1 项"));
    assert!(success(run(&["list"])).lines().any(|n| n == "8.1.4.120"));
    success(run(&["compare", &low, new, "-o", "review.md"]));
    assert!(
        fs::read_to_string(f.0.join("review.md"))
            .unwrap()
            .contains("| CAST_DIGIT_MODE | 1 | 7 |")
    );
    assert_eq!(run(&["--list-versions", "add", new]).status.code(), Some(2));
}

#[test]
fn dm_completion_uses_host_catalog_clap_options_and_working_directory() {
    let f = Fixture::new();
    let data = f.0.join("host data");
    let call = |args: &[&str]| {
        success(
            f.command()
                .env("DM_PLUGIN_DATA_DIR", &data)
                .args(args)
                .output()
                .unwrap(),
        )
    };
    assert_eq!(call(&["__complete", "imp"]), "import\n");
    assert_eq!(
        call(&["__complete", "compare", "--log-level", "de"]),
        "debug\n"
    );
    assert_eq!(call(&["__complete", "compare", "--conf"]), "--config\n");
    let new = "8.1.4.987";
    assert!(call(&["__complete", "import", "8.1.4.98"]).is_empty());
    assert!(!data.exists());
    call(&["add", new]);
    assert!(data.join("manual-versions.txt").is_file());
    assert_eq!(
        call(&["__complete", "--import-defaults", "8.1.4.98"]),
        format!("{new}\n")
    );
    f.write("export with spaces.csv", "");
    assert_eq!(
        call(&["__complete", "import", new, "export with"]),
        "export with spaces.csv\n"
    );
    let manifest: toml::Table = include_str!("../dm-plugin.toml").parse().unwrap();
    assert_eq!(
        manifest["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        manifest["name"].as_str(),
        Some("@guangl/dm-database-upgrade-remind")
    );
    assert_eq!(manifest["completion"].as_bool(), Some(true));
}

#[test]
fn scoped_directories_preserve_legacy_history_and_respect_host_config() {
    let f = Fixture::new();
    let run = |args: &[&str]| {
        f.command()
            .env("DAMENG_CLI_HOME", &f.0)
            .args(args)
            .output()
            .unwrap()
    };
    let legacy = f.0.join("dm-upgrade-remind");
    fs::create_dir(&legacy).unwrap();
    let build = "8.1.4.120";
    fs::write(
        legacy.join("manual-versions.txt"),
        "V8.1.4.120-Build(2026.01.01-123)ENT Pack2\nV8.1.4.120-Build(2026.01.01-123)ENT Pack4\n",
    )
    .unwrap();
    assert!(success(run(&["list"])).lines().any(|line| line == build));
    assert!(success(run(&["add", build])).contains("重复"));
    let previous = f.0.join("@guangl/upgrade-remind");
    fs::create_dir_all(&previous).unwrap();
    fs::rename(
        legacy.join("manual-versions.txt"),
        previous.join("manual-versions.txt"),
    )
    .unwrap();
    assert!(success(run(&["list"])).lines().any(|line| line == build));
    fs::write(
        previous.join("config.toml"),
        include_str!("../config.example.toml"),
    )
    .unwrap();
    assert!(success(run(&["compare"])).contains("默认值不同"));
    let scoped = f.0.join("@guangl/dm-database-upgrade-remind");
    fs::create_dir_all(&scoped).unwrap();
    fs::write(
        scoped.join("config.toml"),
        include_str!("../config.example.toml"),
    )
    .unwrap();
    assert!(!success(run(&["list"])).lines().any(|line| line == build));
    assert!(success(run(&["compare"])).contains("默认值不同"));
    let config = f.0.join("host config");
    fs::create_dir(&config).unwrap();
    fs::write(
        config.join("config.toml"),
        include_str!("../config.example.toml"),
    )
    .unwrap();
    assert!(
        success(
            f.command()
                .env("DM_PLUGIN_CONFIG_DIR", &config)
                .arg("compare")
                .output()
                .unwrap()
        )
        .contains("默认值不同")
    );
}

#[test]
fn html_review_uses_the_configured_suffix_and_escapes_instance_cells() {
    let fixture = Fixture::new();
    let (low, high) = listed_versions(&fixture);
    fixture.write("review.toml", "output = 'review.HTML'\n");
    fixture.write("instance.csv", "NAME,<field>\nCAST_DIGIT_MODE,<&value>\n");
    let run = |low: &str| {
        success(fixture.run(&[
            "compare",
            low,
            &high,
            "-c",
            "review.toml",
            "-i",
            "instance.csv",
        ]));
        fs::read_to_string(fixture.0.join("review.HTML")).unwrap()
    };
    let page = run(&low);
    assert!(page.starts_with("<!doctype html>"));
    assert!(page.contains(&low) && page.contains(&high));
    assert!(page.contains("实例 CSV · &lt;field&gt;</th>"));
    assert!(page.contains("</details></td><td>1</td><td>0</td><td>&lt;&amp;value&gt;</td>"));
    assert!(page.contains("id=\"sources\""));
    assert!(page.contains("data-group=\"unknown\""));
    assert!(page.contains("data-group=\"instance\""));

    let page = run("V8.1.4.120-Build(2026.10.12-99)ENT Pack2");
    assert!(page.contains("源构建缺少默认参数清单"));
    assert!(!page.contains("data-group=\"changed\""));
    assert!(page.contains("</details></td><td>&lt;&amp;value&gt;</td><td>待核实</td><td>0</td>"));
}

#[test]
fn preflight_and_postupgrade_acceptance_follow_recorded_decisions() {
    let f = Fixture::new();
    let (low, high) = listed_versions(&f);
    let bundle = |build: &str, rows: &str| {
        format!(
            "DM-UPGRADE-INSTANCE 1\n{build}\n{}\nNAME,PARA_VALUE,FILE_VALUE\n{rows}",
            rows.lines().count()
        )
    };
    f.write(
        "before",
        &bundle(
            "V8.1.4.80-Build(2025.07.28-285229)ENT Pack88",
            "CAST_DIGIT_MODE,1,0\nCHAR_CHECK_INTEGRATED,1,1\nRETIRED,9,9\n",
        ),
    );
    let compare = [
        "compare",
        "--from",
        "before",
        "--to",
        "8.1.4.116",
        "--checklist",
        "plan.toml",
    ];
    let review = success(f.run(&compare));
    let tasks = review
        .split_once("## 升级待办")
        .unwrap()
        .1
        .split_once("## 默认值不同")
        .unwrap()
        .0;
    assert!(
        tasks.contains("运行值与文件值不同")
            && tasks.contains("整型列")
            && !tasks.contains("CHAR_CHECK_INTEGRATED")
    );
    let template = fs::read_to_string(f.0.join("plan.toml")).unwrap();
    let mut plan: toml::Value = toml::from_str(&template).unwrap();
    assert_eq!(plan["target"].as_str(), Some(high.as_str()));
    plan["target"] = "V8.1.4.116-Build(2025.09.09-292243)ENT Pack6".into();
    f.write("plan.toml", &toml::to_string(&plan).unwrap());
    let verify = [
        "verify",
        "--checklist",
        "plan.toml",
        "--from",
        "after",
        "-o",
        "accepted.md",
    ];
    f.write("after", &bundle(&low, "CAST_DIGIT_MODE,1,1"));
    fails(f.run(&verify), "目标基线版本不符");
    assert!(!f.0.join("accepted.md").exists());
    f.write("after", &bundle(&high, "CAST_DIGIT_MODE,0,0"));
    let result = || fs::read_to_string(f.0.join("accepted.md")).unwrap();
    assert_eq!(f.run(&verify).status.code(), Some(3));
    assert!(result().contains("预期待确认 1 项") && result().contains("采集缺项 1 项"));
    let checks = plan["checks"].as_array_mut().unwrap();
    checks[0]["expected_run"] = "1".into();
    checks[0]["business_result"] = "失败".into();
    checks[0]["business_note"] = "SQL | 演练".into();
    checks[1]
        .as_table_mut()
        .unwrap()
        .insert("expect_absent".into(), true.into());
    let save = |v: &toml::Value| f.write("plan.toml", &toml::to_string(v).unwrap());
    save(&plan);
    assert_eq!(f.run(&verify).status.code(), Some(3));
    assert!(result().contains("偏离预期 1 项") && result().contains("SQL &#124; 演练"));
    f.write(
        "after",
        &bundle(
            "V8.1.4.116-Build(2025.09.09-292243)ENT Pack22",
            "CAST_DIGIT_MODE,1,1",
        ),
    );
    assert_eq!(f.run(&verify).status.code(), Some(3));
    assert!(result().contains("符合预期 2 项") && result().contains("业务待验证或失败 1 项"));
    plan["checks"][0]["business_result"] = "通过".into();
    save(&plan);
    success(f.run(&verify));
    assert!(result().contains("符合预期 2 项"));
    fails(f.run(&compare), "已存在");
    fails(
        f.run(&[
            "verify",
            "--checklist",
            "plan.toml",
            "--from",
            "after",
            "-o",
            "plan.toml",
        ]),
        "路径冲突",
    );
    fails(
        f.run(&[&compare[..5], &["--checklist", "alias", "-o", "alias"]].concat()),
        "路径冲突",
    );
    plan["checks"][1]["expected_run"] = "0".into();
    save(&plan);
    fails(f.run(&verify), "同时要求");
    plan["checks"][1]["name"] = "cast_digit_mode".into();
    save(&plan);
    fails(f.run(&verify), "重复");
    plan["format"] = 2.into();
    save(&plan);
    fails(f.run(&verify), "格式版本");
}

fn snapshot(build: &str, rows: &[&str]) -> String {
    format!(
        "DM-UPGRADE-INSTANCE 1\n{build}\n{}\nNAME,PARA_VALUE,FILE_VALUE\n{}\n",
        rows.len(),
        rows.join("\n")
    )
}

#[test]
fn snapshot_diff_reports_observed_values_without_a_catalog_or_plan() {
    let f = Fixture::new();
    f.write(
        "before",
        &snapshot(
            "V8.1.4.120-Build(2026.10.12-99)ENT Pack2",
            &[
                "RUN_ONLY,1,0",
                "BOTH,1,3",
                "OLD,7,7",
                "SAME,,",
                "FILE_ONLY,1,1",
            ],
        ),
    );
    f.write(
        "after",
        &snapshot(
            "V8.1.4.120-Build(2026.10.12-99)ENT Pack7",
            &[
                "FILE_ONLY,1,2",
                "NEW,9,9",
                "same,,",
                "RUN_ONLY,001,0",
                "BOTH,,\"<a>|b\nc\"",
            ],
        ),
    );
    let args = ["diff", "--before", "before", "--after", "after"];
    let report = success(f.run(&args));
    for source in ["before", "after"] {
        assert!(report.contains(&format!("| 8.1.4.120 | {source} | 5 |")));
    }
    for (category, row) in [
        ("仅运行值变化", "| RUN_ONLY | 1 | 001 | 0 | 0 |"),
        ("仅文件值变化", "| FILE_ONLY | 1 | 1 | 1 | 2 |"),
        (
            "运行值和文件值均变化",
            "| BOTH | 1 | （空字段） | 3 | &lt;a&gt;&#124;b<br>c |",
        ),
        (
            "仅后次采集有",
            "| NEW | （未采集到该参数） | 9 | （未采集到该参数） | 9 |",
        ),
        (
            "仅前次采集有",
            "| OLD | 7 | （未采集到该参数） | 7 | （未采集到该参数） |",
        ),
    ] {
        assert!(report.contains(&format!("{category} 1 项")), "{report}");
        let section = report
            .split("\n## ")
            .find(|s| s.starts_with(category))
            .unwrap();
        assert!(section.contains(row), "{section}");
    }
    assert!(report.contains("两项值均相同 1 项") && !report.contains("| SAME |"));

    f.write("drift.md", "old report");
    let saved = f.run(&[args.as_slice(), &["-o", "drift.md", "--exit-code"]].concat());
    assert_eq!(saved.status.code(), Some(3));
    assert!(saved.stdout.is_empty());
    assert_eq!(fs::read_to_string(f.0.join("drift.md")).unwrap(), report);
}

#[test]
fn snapshot_diff_uses_either_stream_and_ignores_build_only_changes() {
    let f = Fixture::new();
    let records = ["A,1,2", "B,3,4"];
    let before = snapshot("V8.1.4.70-Build(2025.06.01-123)ENT", &records);
    let after = snapshot(
        "V8.1.4.72-Build(2025.07.01-456)ENT",
        &[records[1], records[0]],
    );
    f.write("before", &before);
    f.write("after", &after);
    for (first, second, input) in [("-", "after", &before), ("before", "-", &after)] {
        let args = [
            "diff",
            "--before",
            first,
            "--after",
            second,
            "--exit-code",
            "-o",
            "-",
        ];
        let report = success(with_pipe(&f, &args, input.as_bytes()));
        assert!(report.contains("标准输入") && report.contains("两项值均相同 2 项"));
        assert!(!report.contains("| A |") && !report.contains("| B |"));
    }
    let two_streams = f.run(&["diff", "--before", "-", "--after", "-"]);
    assert_eq!(two_streams.status.code(), Some(2));
    fails(two_streams, "标准输入");
}

#[test]
fn snapshot_diff_preserves_inputs_and_prior_reports_on_errors() {
    let f = Fixture::new();
    let build = "V8.1.4.120-Build(2026.10.12-99)ENT Pack2";
    let valid = snapshot(build, &["K,1,1"]);
    for name in ["before", "after"] {
        f.write(name, &valid);
        fs::hard_link(f.0.join(name), f.0.join(format!("{name}-alias"))).unwrap();
    }
    let args = ["diff", "--before", "before", "--after", "after", "-o"];
    for name in ["before-alias", "after-alias"] {
        fails(f.run(&[args.as_slice(), &[name]].concat()), "路径冲突");
        assert_eq!(fs::read_to_string(f.0.join(name)).unwrap(), valid);
    }
    f.write("drift.md", "previous");
    f.write("after", &valid.replace("\n1\nNAME", "\n2\nNAME"));
    let invalid = f.run(&[args.as_slice(), &["drift.md", "--exit-code"]].concat());
    assert_eq!(invalid.status.code(), Some(1));
    fails(invalid, "记录数不符");
    assert_eq!(
        fs::read_to_string(f.0.join("drift.md")).unwrap(),
        "previous"
    );
}

#[test]
fn native_errors_keep_their_code_in_stderr_and_the_error_log() {
    let f = Fixture::new();
    let output = f.run(&[
        "compare",
        "--from",
        "missing.dmbundle",
        "--to",
        "8.1.4.116",
        "--log-file",
        "review.log",
    ]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr.contains("[DMR-IO-006]") && stderr.contains("os error 2"));
    assert!(
        fs::read_to_string(f.0.join("review.log"))
            .unwrap()
            .contains(stderr.trim_end())
    );

    let output = f
        .command()
        .env("XDG_STATE_HOME", f.0.join("state"))
        .args(["import", "--bundle", "missing.dmbundle"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let (message, path) = stderr.trim_end().split_once("\n错误日志：").unwrap();
    let log = fs::read_to_string(path).unwrap();
    assert!(message.contains("[DMR-IO-006]") && log.contains(message));

    f.write("blocked-state", "existing");
    let output = f
        .command()
        .env("XDG_STATE_HOME", f.0.join("blocked-state"))
        .args(["import", "--bundle", "missing.dmbundle"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr.contains("[DMR-IO-006]") && stderr.contains("无法保存错误日志"));
}

#[test]
fn early_io_failures_are_available_without_an_open_review_log() {
    let f = Fixture::new();
    f.write("file", "existing input");
    for (args, code) in [
        (vec!["--config", "missing.toml"], "[DMR-IO-006]"),
        (
            vec!["verify", "--checklist", "missing.toml", "--from", "after"],
            "[DMR-IO-006]",
        ),
        (vec!["--install-data"], "安装"),
    ] {
        let result = f
            .command()
            .env("XDG_STATE_HOME", f.0.join("state"))
            .env("DM_PLUGIN_DATA_DIR", f.0.join("file").join("data"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        let stderr = String::from_utf8(result.stderr).unwrap();
        let (message, path) = stderr.trim_end().split_once("\n错误日志：").unwrap();
        assert!(message.contains(code) && message.contains("[DMR-IO-"));
        assert!(
            fs::read_to_string(path)
                .unwrap()
                .contains(&message.replace('\\', "\\\\"))
        );
    }
    assert_eq!(
        fs::read_to_string(f.0.join("file")).unwrap(),
        "existing input"
    );
}
