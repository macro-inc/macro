use std::{
    cell::RefCell,
    io::{self, Write},
    num::NonZeroUsize,
    process::ExitCode,
};

use clap::{CommandFactory, Parser, error::ErrorKind};
use rootcause::{Report, report};

use crate::core::{
    LocalTokenProvider, LocalTokenSession, ResolvedClaims, SeedIdentity, TokenEnvironment,
};

use super::*;

#[test]
fn command_definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn parses_defaults_when_no_flags_are_supplied() {
    let cli = Cli::try_parse_from(["generate_local_e2e_token"]).unwrap();

    assert_eq!(TokenRequest::from(cli), TokenRequest::default());
}

#[test]
fn parses_all_flags_in_separate_and_equals_forms() {
    let separate = Cli::try_parse_from([
        "generate_local_e2e_token",
        "--email",
        "bob@example.com",
        "--macro-user-id",
        "macro|bob@example.com",
        "--fusion-user-id",
        "macro|bob@example.com",
        "--expiry-seconds",
        "28800",
        "--organization-id",
        "42",
        "--issuer",
        "local-test",
    ])
    .unwrap();

    let equals = Cli::try_parse_from([
        "generate_local_e2e_token",
        "--email=bob@example.com",
        "--macro-user-id=macro|bob@example.com",
        "--fusion-user-id=macro|bob@example.com",
        "--expiry-seconds=28800",
        "--organization-id=42",
        "--issuer=local-test",
    ])
    .unwrap();

    let expected = TokenRequest {
        email: Some("bob@example.com".to_owned()),
        macro_user_id: Some(MacroUserIdStr::try_from("macro|bob@example.com".to_owned()).unwrap()),
        fusion_user_id: Some("macro|bob@example.com".to_owned()),
        expiry_seconds: NonZeroUsize::new(28800),
        organization_id: Some(42),
        issuer: Some("local-test".to_owned()),
    };

    assert_eq!(TokenRequest::from(separate), expected);
    assert_eq!(TokenRequest::from(equals), expected);
}

#[test]
fn rejects_zero_and_non_integer_expiry_seconds() {
    for args in [
        vec!["generate_local_e2e_token", "--expiry-seconds", "0"],
        vec!["generate_local_e2e_token", "--expiry-seconds=-1"],
        vec!["generate_local_e2e_token", "--expiry-seconds", "abc"],
    ] {
        let error = Cli::try_parse_from(args.clone()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation, "{args:?}");
    }
}

#[test]
fn rejects_invalid_organization_id() {
    for raw in ["not-an-int", "999999999999"] {
        let error = Cli::try_parse_from(["generate_local_e2e_token", "--organization-id", raw])
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation, "{raw}");
    }
}

#[test]
fn accepts_negative_organization_id_in_separate_and_equals_forms() {
    let separate =
        Cli::try_parse_from(["generate_local_e2e_token", "--organization-id", "-1"]).unwrap();
    let equals = Cli::try_parse_from(["generate_local_e2e_token", "--organization-id=-1"]).unwrap();

    assert_eq!(TokenRequest::from(separate).organization_id, Some(-1));
    assert_eq!(TokenRequest::from(equals).organization_id, Some(-1));
}

#[test]
fn rejects_invalid_email_and_macro_user_id() {
    for raw in ["not-an-email", " e2e@macro.local ", "", "   "] {
        let error = Cli::try_parse_from(["generate_local_e2e_token", "--email", raw]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation, "--email {raw:?}");
    }

    for raw in [
        "e2e@macro.local",
        "macro|",
        "MACRO|e2e@macro.local",
        "not-a-user-id",
        "",
    ] {
        let error =
            Cli::try_parse_from(["generate_local_e2e_token", "--macro-user-id", raw]).unwrap_err();
        assert_eq!(
            error.kind(),
            ErrorKind::ValueValidation,
            "--macro-user-id {raw:?}"
        );
    }
}

#[test]
fn rejects_empty_or_whitespace_text_flags() {
    for flag in ["--fusion-user-id", "--issuer"] {
        for raw in ["", "   "] {
            let error = Cli::try_parse_from(["generate_local_e2e_token", flag, raw]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::ValueValidation, "{flag}={raw:?}");
        }
    }
}

#[test]
fn rejects_unknown_flags_including_env() {
    for args in [
        vec!["generate_local_e2e_token", "--env", "prod"],
        vec!["generate_local_e2e_token", "--env", "dev"],
        vec!["generate_local_e2e_token", "--unknown-flag", "value"],
    ] {
        let error = Cli::try_parse_from(args.clone()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{args:?}");
        assert_eq!(error.exit_code(), 2);
    }
}

#[test]
fn help_flag_exits_with_zero() {
    let error = Cli::try_parse_from(["generate_local_e2e_token", "--help"]).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::DisplayHelp);
    assert_eq!(error.exit_code(), 0);
}

#[test]
fn outcome_maps_exhaustively_to_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
}

struct FakeSession {
    environment: TokenEnvironment,
    claims: std::rc::Rc<RefCell<Option<ResolvedClaims>>>,
    result: Result<String, &'static str>,
}

impl LocalTokenSession for FakeSession {
    fn environment(&self) -> &TokenEnvironment {
        &self.environment
    }

    fn encode_token(&self, claims: &ResolvedClaims) -> Result<String, Report> {
        *self.claims.borrow_mut() = Some(claims.clone());
        self.result.clone().map_err(|msg| report!("{msg}"))
    }
}

struct FakeProvider {
    claims: std::rc::Rc<RefCell<Option<ResolvedClaims>>>,
    encode_result: Result<&'static str, &'static str>,
}

impl LocalTokenProvider for FakeProvider {
    type Session = FakeSession;

    fn load(&self) -> Result<Self::Session, Report> {
        Ok(FakeSession {
            environment: TokenEnvironment {
                default_email: "e2e@macro.local".to_owned(),
                users: vec![SeedIdentity {
                    email: "e2e@macro.local".to_owned(),
                    user_id: "macro|e2e@macro.local".to_owned(),
                    fusion_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
                    macro_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
                }],
                config_expiry_seconds: None,
            },
            claims: std::rc::Rc::clone(&self.claims),
            result: self.encode_result.map(str::to_owned),
        })
    }
}

#[test]
fn execute_writes_bare_token_and_single_newline_on_success() {
    let cli = Cli::try_parse_from(["generate_local_e2e_token"]).unwrap();
    let claims = std::rc::Rc::new(RefCell::new(None));
    let provider = FakeProvider {
        claims: std::rc::Rc::clone(&claims),
        encode_result: Ok("eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiJsb2NhbCJ9.signature"),
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = execute(cli, &provider, &mut stdout, &mut stderr);

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(
        String::from_utf8(stdout).unwrap(),
        "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiJsb2NhbCJ9.signature\n"
    );
    assert!(stderr.is_empty());
    assert_eq!(
        *claims.borrow(),
        Some(ResolvedClaims {
            fusion_user_id: "00000000-0000-0000-0003-000000000001".to_owned(),
            macro_user_id: "macro|e2e@macro.local".to_owned(),
            organization_id: None,
            issuer: None,
            expiry_seconds: None,
        })
    );
}

#[test]
fn execute_writes_only_stderr_on_failure() {
    let cli = Cli::try_parse_from(["generate_local_e2e_token"]).unwrap();
    let provider = FakeProvider {
        claims: std::rc::Rc::new(RefCell::new(None)),
        encode_result: Err("signing key missing"),
    };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();

    let outcome = execute(cli, &provider, &mut stdout, &mut stderr);

    assert_eq!(outcome, Outcome::Failed);
    assert!(stdout.is_empty());
    assert!(
        String::from_utf8(stderr)
            .unwrap()
            .contains("signing key missing")
    );
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn execute_does_not_echo_token_when_stdout_write_fails() {
    let secret_token = "eyJhbGciOiJSUzI1NiJ9.super-sensitive-jwt-body.sig";
    let cli = Cli::try_parse_from(["generate_local_e2e_token"]).unwrap();
    let provider = FakeProvider {
        claims: std::rc::Rc::new(RefCell::new(None)),
        encode_result: Ok(secret_token),
    };
    let mut stderr = Vec::new();

    let outcome = execute(cli, &provider, FailingWriter, &mut stderr);

    assert_eq!(outcome, Outcome::Failed);
    let stderr_text = String::from_utf8(stderr).unwrap();
    assert!(stderr_text.contains("failed to write token to stdout"));
    assert!(!stderr_text.contains(secret_token));
}
