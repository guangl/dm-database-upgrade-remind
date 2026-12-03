fn main() -> std::process::ExitCode {
    dm_database_upgrade_remind::cli(env!("CARGO_BIN_NAME"))
}
