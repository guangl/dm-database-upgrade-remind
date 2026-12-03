use crate::{Failure, cli, manager, output, releases};
use clap_complete::engine::{CompletionCandidate, complete};
use std::ffi::{OsStr, OsString};

pub fn builds(prefix: &OsStr) -> Vec<CompletionCandidate> {
    let Ok(known) = manager::plugin_data_dir().and_then(|dir| releases::known_numbers(&dir)) else {
        return Vec::new();
    };
    known
        .filter(|s| s.as_bytes().starts_with(prefix.as_encoded_bytes()))
        .map(CompletionCandidate::new)
        .collect()
}

// The dm host passes plugin arguments through the cursor, including an empty
// final argument after a space. Its wire format is one unquoted value per line.
pub fn respond(mut words: Vec<OsString>) -> Result<(), Failure> {
    if words.is_empty() {
        words.push(OsString::new());
    }
    // The legacy exclusive option takes the same two operands as the subcommand.
    if words
        .first()
        .is_some_and(|word| word == "--import-defaults")
        && words.len() > 1
    {
        words[0] = "import".into();
    }
    words.insert(0, "dm-database-upgrade-remind".into());
    let index = words.len() - 1;
    let cwd = std::env::current_dir().map_err(|e| crate::diagnostic::io_error(&e))?;
    let values = complete(&mut cli::command(), words, index, Some(&cwd))
        .map_err(|e| crate::diagnostic::io_error(&e))?;
    let mut lines = String::new();
    for candidate in values {
        if let Some(value) = candidate.get_value().to_str()
            && !value.is_empty()
            && !value.chars().any(char::is_control)
        {
            lines.push_str(value);
            lines.push('\n');
        }
    }
    output::stdout(&lines)
}
