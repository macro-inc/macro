use super::*;

use std::io::Cursor;
use std::path::{Path, PathBuf};

use clap::CommandFactory as _;

#[test]
fn cli_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_invocations_and_maps_environments_exhaustively() {
    let dev = Cli::try_parse_from(["generate_keys", "--env", "dev"]).expect("valid dev invocation");
    assert_eq!(dev.env, TargetEnv::Dev);
    assert!(matches!(Environment::from(dev.env), Environment::Develop));
    assert_eq!(dev.output_dir.as_path(), Path::new(DEFAULT_OUTPUT_DIR));
    assert!(!dev.overwrite);
    assert!(!dev.yes);
    assert!(!dev.json);

    let prod = Cli::try_parse_from([
        "generate_keys",
        "--env",
        "prod",
        "--output-dir",
        "/tmp/keys",
        "--overwrite",
        "--yes",
        "--json",
    ])
    .expect("valid prod invocation");
    assert_eq!(prod.env, TargetEnv::Prod);
    assert!(matches!(
        Environment::from(prod.env),
        Environment::Production
    ));
    assert_eq!(prod.output_dir.as_path(), Path::new("/tmp/keys"));
    assert!(prod.overwrite);
    assert!(prod.yes);
    assert!(prod.json);
}

#[test]
fn rejects_missing_env_positional_env_unsupported_env_and_invalid_output_dir() {
    // Missing --env must fail (no silent dev default).
    assert!(Cli::try_parse_from(["generate_keys"]).is_err());

    // Legacy positional env must fail.
    assert!(Cli::try_parse_from(["generate_keys", "dev"]).is_err());

    // Unsupported environments must fail.
    assert!(Cli::try_parse_from(["generate_keys", "--env", "local"]).is_err());
    assert!(Cli::try_parse_from(["generate_keys", "--env", "staging"]).is_err());

    // Empty and NUL-containing output directories must fail at clap boundary.
    assert!(Cli::try_parse_from(["generate_keys", "--env", "dev", "--output-dir", ""]).is_err());
    assert!(
        Cli::try_parse_from(["generate_keys", "--env", "dev", "--output-dir", "bad\0path"])
            .is_err()
    );
}

#[test]
fn confirm_generation_fails_closed_on_non_tty_eof_and_denial_and_accepts_affirmative() {
    let plan = ConfirmationPlan {
        environment: Environment::Production,
        output_dir: PathBuf::from("./output"),
        existing_files: vec![PathBuf::from("./output/private.pem")],
    };

    // --yes bypasses prompting even when non-interactive.
    let mut diag = Vec::new();
    confirm_generation(true, false, Cursor::new(b""), &mut diag, &plan).expect("--yes bypasses");
    assert!(diag.is_empty());

    // Non-TTY without --yes refuses and prints details to stderr.
    let mut diag = Vec::new();
    let err = confirm_generation(false, false, Cursor::new(b"y\n"), &mut diag, &plan)
        .expect_err("non-TTY must refuse");
    assert!(matches!(
        err,
        Refusal::NonInteractiveConfirmationRequired { .. }
    ));
    let stderr = String::from_utf8(diag).expect("utf8");
    assert!(stderr.contains("macro_access_token_prod"), "{stderr}");
    assert!(stderr.contains("./output/private.pem"), "{stderr}");

    // Interactive EOF refuses.
    let mut diag = Vec::new();
    let err = confirm_generation(false, true, Cursor::new(b""), &mut diag, &plan)
        .expect_err("EOF must refuse");
    assert!(matches!(err, Refusal::ConfirmationDenied { .. }));

    // Interactive "n" or blank line refuses.
    let mut diag = Vec::new();
    let err = confirm_generation(false, true, Cursor::new(b"n\n"), &mut diag, &plan)
        .expect_err("n must refuse");
    assert!(matches!(err, Refusal::ConfirmationDenied { .. }));

    let mut diag = Vec::new();
    let err = confirm_generation(false, true, Cursor::new(b"\n"), &mut diag, &plan)
        .expect_err("empty line must refuse");
    assert!(matches!(err, Refusal::ConfirmationDenied { .. }));

    // Interactive "y" and "YES" succeed.
    let mut diag = Vec::new();
    confirm_generation(false, true, Cursor::new(b"y\n"), &mut diag, &plan).expect("y confirms");
    let mut diag = Vec::new();
    confirm_generation(false, true, Cursor::new(b"YES\r\n"), &mut diag, &plan)
        .expect("YES confirms");
}

#[test]
fn write_report_emits_single_line_json_or_human_summary_without_secrets() {
    let report = GeneratedKeyReport {
        environment: Environment::Develop,
        kid: "macro_access_token_dev",
        alg: "RS256",
        kty: "RSA",
        private_key_path: PathBuf::from("./output/private.pem"),
        public_key_path: PathBuf::from("./output/public.pem"),
        jwks_path: PathBuf::from("./output/jwks.json"),
    };

    let mut json_buf = Vec::new();
    write_report(&mut json_buf, true, &report).expect("write json");
    let json_text = String::from_utf8(json_buf).expect("utf8");
    assert!(json_text.ends_with('\n'));
    assert_eq!(json_text.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).expect("valid JSON");
    assert_eq!(parsed["environment"], "dev");
    assert_eq!(parsed["kid"], "macro_access_token_dev");
    assert_eq!(parsed["alg"], "RS256");
    assert_eq!(parsed["kty"], "RSA");
    assert_eq!(parsed["private_key_path"], "./output/private.pem");
    assert_eq!(parsed["public_key_path"], "./output/public.pem");
    assert_eq!(parsed["jwks_path"], "./output/jwks.json");

    let mut human_buf = Vec::new();
    write_report(&mut human_buf, false, &report).expect("write human");
    let human_text = String::from_utf8(human_buf).expect("utf8");
    assert!(
        human_text.contains("macro_access_token_dev"),
        "{human_text}"
    );
    assert!(human_text.contains("./output/private.pem"), "{human_text}");
    assert!(human_text.contains("./output/public.pem"), "{human_text}");
    assert!(human_text.contains("./output/jwks.json"), "{human_text}");
}
