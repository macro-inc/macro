use std::ffi::OsString;

use crate::core::identity::{self, Agent};

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}
#[test]
fn recipe_is_the_first_plain_argument_of_just() {
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "check", "full"])),
        Some("check".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&[
            "just",
            "-f",
            "justfile",
            "--set",
            "x",
            "1",
            "X=2",
            "rust-check"
        ])),
        Some("rust-check".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "apps/web/build-wasm"])),
        Some("apps/web/build-wasm".to_string())
    );
    assert_eq!(
        identity::recipe_from_just_args(&os(&["just", "--list"])),
        None
    );
}

#[test]
fn detects_agents_from_their_environment() {
    let env_of = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    };

    assert_eq!(
        Agent::detect(env_of(&[("AI_AGENT", "claude-code_2-1-322_agent")])),
        Agent::ClaudeCode
    );
    assert_eq!(
        Agent::detect(env_of(&[("AI_AGENT", "something-new")])),
        Agent::Other
    );
    assert_eq!(
        Agent::detect(env_of(&[("CLAUDECODE", "1")])),
        Agent::ClaudeCode
    );
    assert_eq!(
        Agent::detect(env_of(&[("CODEX_SANDBOX", "seatbelt")])),
        Agent::Codex
    );
    assert_eq!(
        Agent::detect(env_of(&[("CURSOR_AGENT", "1")])),
        Agent::Cursor
    );
    assert_eq!(Agent::detect(env_of(&[("CLAUDECODE", "")])), Agent::Human);
    assert_eq!(Agent::detect(env_of(&[])), Agent::Human);
}
