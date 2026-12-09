use std::ffi::OsString;

use crate::core::identity::{Agent, Declarations, JustInvocation, UserIdentity};

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}
fn recipe(arguments: &[&str]) -> Option<String> {
    let strings = |values: &[&str]| values.iter().map(|value| value.to_string()).collect();
    JustInvocation::parse(&os(arguments)).recipe(|path| {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        match path.as_slice() {
            [] => Declarations {
                modules: strings(&["rust", "web"]),
                aliases: vec![
                    ("clippy".to_string(), "rust::clippy".to_string()),
                    ("lint".to_string(), "clippy".to_string()),
                    ("loop".to_string(), "loop".to_string()),
                ],
            },
            ["web"] => Declarations {
                modules: strings(&["sqlx", "web"]),
                aliases: vec![],
            },
            _ => Declarations::default(),
        }
    })
}

#[test]
fn recipe_is_the_module_path_and_recipe_of_just() {
    assert_eq!(recipe(&["just", "check", "full"]).as_deref(), Some("check"));
    assert_eq!(
        recipe(&[
            "just",
            "-f",
            "justfile",
            "--set",
            "x",
            "1",
            "X=2",
            "rust-check"
        ])
        .as_deref(),
        Some("rust-check")
    );
    assert_eq!(
        recipe(&["just", "rust", "clippy", "-p", "x"]).as_deref(),
        Some("rust::clippy")
    );
    assert_eq!(
        recipe(&["just", "web", "sqlx", "prepare"]).as_deref(),
        Some("web::sqlx::prepare")
    );
    assert_eq!(recipe(&["just", "web"]).as_deref(), Some("web"));
    assert_eq!(
        recipe(&["just", "rust::clippy"]).as_deref(),
        Some("rust::clippy")
    );
    assert_eq!(recipe(&["just", "test", "rust"]).as_deref(), Some("test"));
    assert_eq!(
        recipe(&["just", "web::sqlx", "prepare"]).as_deref(),
        Some("web::sqlx::prepare")
    );
    assert_eq!(
        recipe(&["just", "web", "test", "web"]).as_deref(),
        Some("web::test")
    );
    assert_eq!(
        recipe(&["just", "clippy", "-p", "x"]).as_deref(),
        Some("rust::clippy")
    );
    assert_eq!(recipe(&["just", "lint"]).as_deref(), Some("rust::clippy"));
    assert_eq!(recipe(&["just", "loop"]), None);
    assert_eq!(
        recipe(&["just", "apps/web/build-wasm"]).as_deref(),
        Some("apps/web/build-wasm")
    );
    assert_eq!(recipe(&["just", "--list"]), None);
    assert_eq!(recipe(&["just", "Has Space"]), None);
}

#[test]
fn just_invocation_keeps_the_justfile_option() {
    for arguments in [
        &["just", "--justfile", "x/justfile", "a"][..],
        &["just", "--justfile=x/justfile", "a"][..],
        &["just", "-fx/justfile", "a"][..],
    ] {
        let invocation = JustInvocation::parse(&os(arguments));
        assert_eq!(invocation.justfile, Some(OsString::from("x/justfile")));
        assert_eq!(invocation.words, vec!["a".to_string()]);
    }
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
    assert_eq!(
        Agent::detect(env_of(&[("ANTIGRAVITY_AGENT", "1")])),
        Agent::Antigravity
    );
    assert_eq!(
        Agent::detect(env_of(&[("AI_AGENT", "agy_1-0")])),
        Agent::Antigravity
    );
    assert_eq!(Agent::detect(env_of(&[("CLAUDECODE", "")])), Agent::Human);
    assert_eq!(Agent::detect(env_of(&[])), Agent::Human);
}

#[test]
fn user_identity_sends_the_login_a_pseudonym_or_nothing() {
    assert_eq!(
        UserIdentity::Login.of("someone"),
        Some("someone".to_string())
    );
    let hashed = UserIdentity::Hashed.of("someone").unwrap();
    assert_eq!(hashed.len(), 12);
    assert_ne!(hashed, "someone");
    assert_eq!(UserIdentity::Hashed.of("someone"), Some(hashed));
    assert_eq!(UserIdentity::Omitted.of("someone"), None);
}
