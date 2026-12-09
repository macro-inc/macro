//! Subprocess tests for the `generate_local_e2e_token` CLI binary.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use macro_auth::macro_api_token::MacroApiToken;
use tempfile::NamedTempFile;

const BIN: &str = env!("CARGO_BIN_EXE_generate_local_e2e_token");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|dir| dir.join("Cargo.lock").is_file())
        .expect("workspace root containing Cargo.lock")
        .to_path_buf()
}

fn local_fixture_keys() -> (String, String) {
    let identity_dir = repo_root().join("tooling/xtask/crates/xtask_local/src/local/identity");
    let private_pem = fs::read_to_string(identity_dir.join("macro-api-token.local.private.pem"))
        .expect("read local fixture private key");
    let public_pem = fs::read_to_string(identity_dir.join("macro-api-token.local.public.pem"))
        .expect("read local fixture public key");

    (private_pem, public_pem)
}

fn write_env_file(contents: &str) -> NamedTempFile {
    let mut file = NamedTempFile::new().expect("create temp env file");
    file.write_all(contents.as_bytes())
        .expect("write temp env file");
    file.flush().expect("flush temp env file");
    file
}

fn pem_as_single_line_dotenv_value(pem: &str) -> String {
    pem.replace('\n', "\\n")
}

#[test]
fn help_exits_zero_on_stdout_with_empty_stderr() {
    let output = Command::new(BIN)
        .env_clear()
        .arg("--help")
        .output()
        .expect("run --help");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8(output.stdout).expect("UTF-8 help output");
    assert!(stdout.contains("--email"));
    assert!(stdout.contains("--macro-user-id"));
    assert!(stdout.contains("--fusion-user-id"));
    assert!(stdout.contains("--expiry-seconds"));
    assert!(stdout.contains("--organization-id"));
    assert!(stdout.contains("--issuer"));
}

#[test]
fn invalid_and_unknown_arguments_exit_2_with_empty_stdout() {
    let invalid_invocations: &[&[&str]] = &[
        &["--env", "prod"],
        &["--unknown-flag", "value"],
        &["--expiry-seconds", "0"],
        &["--organization-id", "not-an-int"],
        &["--macro-user-id", "not-a-user-id"],
        &["--issuer", "   "],
    ];

    for args in invalid_invocations {
        let output = Command::new(BIN)
            .env_clear()
            .args(*args)
            .output()
            .expect("run CLI with invalid args");

        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn default_invocation_emits_bare_jwt_on_stdout_and_empty_stderr() {
    let (private_pem, public_pem) = local_fixture_keys();
    let env_file = write_env_file(&format!(
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY=\"{}\"\n",
        pem_as_single_line_dotenv_value(&private_pem)
    ));

    let output = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", env_file.path())
        .output()
        .expect("run CLI with default args");

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8(output.stdout).expect("UTF-8 token stdout");
    assert!(stdout.ends_with('\n'));
    assert_eq!(stdout.matches('\n').count(), 1);
    let token = stdout.trim_end_matches('\n');
    assert_eq!(token.split('.').count(), 3);

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&["local"]);
    let decoded = jsonwebtoken::decode::<MacroApiToken>(
        token,
        &DecodingKey::from_rsa_pem(public_pem.as_bytes()).expect("public decoding key"),
        &validation,
    )
    .expect("decode emitted JWT");

    assert_eq!(decoded.claims.macro_user_id, "macro|e2e@macro.local");
    assert_eq!(
        decoded.claims.fusion_user_id,
        "00000000-0000-0000-0003-000000000001"
    );
    assert_eq!(decoded.claims.macro_organization_id, None);
    assert_eq!(decoded.claims.iss, "local");
}

#[test]
fn explicit_flags_override_claims_and_preserve_bare_token_output() {
    let (private_pem, public_pem) = local_fixture_keys();
    let env_file = write_env_file(&format!(
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY=\"{}\"\n",
        pem_as_single_line_dotenv_value(&private_pem)
    ));

    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after epoch")
        .as_secs() as usize;

    let output = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", env_file.path())
        .args([
            "--email",
            "custom@example.com",
            "--macro-user-id",
            "macro|custom@example.com",
            "--fusion-user-id",
            "macro|custom@example.com",
            "--expiry-seconds",
            "120",
            "--organization-id",
            "42",
            "--issuer",
            "local-custom",
        ])
        .output()
        .expect("run CLI with explicit flags");

    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after epoch")
        .as_secs() as usize;

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8(output.stdout).expect("UTF-8 token stdout");
    assert!(stdout.ends_with('\n'));
    assert_eq!(stdout.matches('\n').count(), 1);
    let token = stdout.trim_end_matches('\n');

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&["local-custom"]);
    let decoded = jsonwebtoken::decode::<MacroApiToken>(
        token,
        &DecodingKey::from_rsa_pem(public_pem.as_bytes()).expect("public decoding key"),
        &validation,
    )
    .expect("decode emitted JWT");

    assert_eq!(decoded.claims.macro_user_id, "macro|custom@example.com");
    assert_eq!(decoded.claims.fusion_user_id, "macro|custom@example.com");
    assert_eq!(decoded.claims.macro_organization_id, Some(42));
    assert_eq!(decoded.claims.iss, "local-custom");
    assert!(decoded.claims.exp >= before + 120 && decoded.claims.exp <= after + 120);
}

#[test]
fn env_file_issuer_and_expiry_apply_when_flags_are_omitted() {
    let (private_pem, public_pem) = local_fixture_keys();
    let env_file = write_env_file(&format!(
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY=\"{}\"\nMACRO_API_TOKEN_ISSUER=env-issuer\nMACRO_API_TOKEN_EXPIRY_SECONDS=180\n",
        pem_as_single_line_dotenv_value(&private_pem)
    ));

    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after epoch")
        .as_secs() as usize;

    let output = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", env_file.path())
        .output()
        .expect("run CLI with env issuer and expiry");

    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time after epoch")
        .as_secs() as usize;

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let token = String::from_utf8(output.stdout)
        .expect("UTF-8 token stdout")
        .trim_end_matches('\n')
        .to_owned();

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&["env-issuer"]);
    let decoded = jsonwebtoken::decode::<MacroApiToken>(
        &token,
        &DecodingKey::from_rsa_pem(public_pem.as_bytes()).expect("public decoding key"),
        &validation,
    )
    .expect("decode emitted JWT");

    assert_eq!(decoded.claims.iss, "env-issuer");
    assert!(decoded.claims.exp >= before + 180 && decoded.claims.exp <= after + 180);
}

#[test]
fn operational_failures_exit_1_with_empty_stdout_and_no_secret_echo() {
    let missing_key_env = write_env_file("MACRO_API_TOKEN_ISSUER=local\n");
    let missing_key = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", missing_key_env.path())
        .output()
        .expect("run CLI without signing key");

    assert_eq!(missing_key.status.code(), Some(1));
    assert!(missing_key.stdout.is_empty());
    let missing_stderr = String::from_utf8(missing_key.stderr).expect("UTF-8 stderr");
    assert!(missing_stderr.contains("MACRO_API_TOKEN_PRIVATE_SECRET_KEY"));

    let sentinel_secret = "not-a-real-key-sentinel-9f8e7d6c";
    let invalid_key_env = write_env_file(&format!(
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY={sentinel_secret}\n"
    ));
    let invalid_key = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", invalid_key_env.path())
        .output()
        .expect("run CLI with invalid signing key");

    assert_eq!(invalid_key.status.code(), Some(1));
    assert!(invalid_key.stdout.is_empty());
    let invalid_stderr = String::from_utf8(invalid_key.stderr).expect("UTF-8 stderr");
    assert!(!invalid_stderr.is_empty());
    assert!(!invalid_stderr.contains(sentinel_secret));

    let malformed_secret = "malformed-dotenv-secret-sentinel-1a2b3c";
    let malformed_env = write_env_file(&format!("BROKEN LINE {malformed_secret}\n"));
    let malformed = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", malformed_env.path())
        .output()
        .expect("run CLI with malformed dotenv");

    assert_eq!(malformed.status.code(), Some(1));
    assert!(malformed.stdout.is_empty());
    let malformed_stderr = String::from_utf8(malformed.stderr).expect("UTF-8 stderr");
    assert!(!malformed_stderr.is_empty());
    assert!(!malformed_stderr.contains(malformed_secret));

    let zero_expiry_env = write_env_file("MACRO_API_TOKEN_EXPIRY_SECONDS=0\n");
    let zero_expiry = Command::new(BIN)
        .env_clear()
        .env("LOCAL_E2E_ENV_FILE", zero_expiry_env.path())
        .output()
        .expect("run CLI with zero config expiry");

    assert_eq!(zero_expiry.status.code(), Some(1));
    assert!(zero_expiry.stdout.is_empty());
    let zero_stderr = String::from_utf8(zero_expiry.stderr).expect("UTF-8 stderr");
    assert!(zero_stderr.contains("MACRO_API_TOKEN_EXPIRY_SECONDS"));
}
