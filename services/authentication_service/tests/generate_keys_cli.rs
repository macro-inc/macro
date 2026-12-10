//! Subprocess contract tests for the `generate_keys` operator CLI.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rsa::{
    RsaPrivateKey, RsaPublicKey, pkcs1::DecodeRsaPrivateKey as _, pkcs8::DecodePublicKey as _,
    traits::PublicKeyParts as _,
};

const BIN: &str = env!("CARGO_BIN_EXE_generate_keys");
static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "generate_keys_cli_test_{label}_{}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        self.0.as_path()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn verify_generated_artifacts(dir: &Path, expected_kid: &str) -> String {
    let private_path = dir.join("private.pem");
    let public_path = dir.join("public.pem");
    let jwks_path = dir.join("jwks.json");

    let private_pem = fs::read_to_string(&private_path).expect("read private.pem");
    let public_pem = fs::read_to_string(&public_path).expect("read public.pem");
    let jwks_raw = fs::read_to_string(&jwks_path).expect("read jwks.json");

    #[cfg(unix)]
    {
        let mode = fs::metadata(&private_path)
            .expect("private.pem metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "private.pem must have mode 0600, got {mode:o}");
    }

    let private_key =
        RsaPrivateKey::from_pkcs1_pem(&private_pem).expect("valid PKCS#1 private PEM");
    let public_key =
        RsaPublicKey::from_public_key_pem(&public_pem).expect("valid PKCS#8 public PEM");
    assert_eq!(private_key.to_public_key(), public_key);
    assert_eq!(public_key.size() * 8, 2048);

    let jwks: serde_json::Value = serde_json::from_str(&jwks_raw).expect("valid JWKS JSON");
    let keys = jwks["keys"].as_array().expect("jwks.keys array");
    assert_eq!(keys.len(), 1);
    let jwk = &keys[0];
    assert_eq!(jwk["kty"], "RSA");
    assert_eq!(jwk["use"], "sig");
    assert_eq!(jwk["kid"], expected_kid);
    assert_eq!(jwk["alg"], "RS256");
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(jwk["n"].as_str().expect("jwk.n string"))
            .expect("base64url n"),
        public_key.n().to_bytes_be()
    );
    assert_eq!(
        URL_SAFE_NO_PAD
            .decode(jwk["e"].as_str().expect("jwk.e string"))
            .expect("base64url e"),
        public_key.e().to_bytes_be()
    );

    private_pem
}

fn assert_no_private_key_leak(stdout: &str, stderr: &str, private_pem: &str) {
    let private_body_line = private_pem
        .lines()
        .nth(1)
        .expect("private key PEM body line");
    assert!(!stdout.contains("BEGIN RSA PRIVATE KEY"), "{stdout}");
    assert!(!stderr.contains("BEGIN RSA PRIVATE KEY"), "{stderr}");
    assert!(!stdout.contains(private_body_line), "{stdout}");
    assert!(!stderr.contains(private_body_line), "{stderr}");
}

#[test]
fn help_exits_zero_and_missing_or_invalid_env_exits_two() {
    let help = Command::new(BIN)
        .arg("--help")
        .stdin(Stdio::null())
        .output()
        .expect("run --help");
    assert_eq!(help.status.code(), Some(0));
    let stdout = String::from_utf8(help.stdout).expect("utf8");
    assert!(stdout.contains("--env"), "{stdout}");
    assert!(stdout.contains("--output-dir"), "{stdout}");
    assert!(stdout.contains("--overwrite"), "{stdout}");
    assert!(stdout.contains("--yes"), "{stdout}");
    assert!(stdout.contains("--json"), "{stdout}");

    let missing_env = Command::new(BIN)
        .stdin(Stdio::null())
        .output()
        .expect("run without --env");
    assert_eq!(missing_env.status.code(), Some(2));
    assert!(missing_env.stdout.is_empty());

    let positional_env = Command::new(BIN)
        .arg("dev")
        .stdin(Stdio::null())
        .output()
        .expect("run with legacy positional env");
    assert_eq!(positional_env.status.code(), Some(2));
    assert!(positional_env.stdout.is_empty());

    let invalid_env = Command::new(BIN)
        .args(["--env", "staging"])
        .stdin(Stdio::null())
        .output()
        .expect("run with invalid --env");
    assert_eq!(invalid_env.status.code(), Some(2));
    assert!(invalid_env.stdout.is_empty());
}

#[test]
fn fresh_dev_human_and_json_outputs_write_valid_0600_artifacts_without_leaking_private_key() {
    let human_dir = TempDir::new("dev_human");
    let human_out = human_dir.path().join("keys");
    let human = Command::new(BIN)
        .args(["--env", "dev", "--output-dir"])
        .arg(&human_out)
        .stdin(Stdio::null())
        .output()
        .expect("run dev human");
    assert_eq!(human.status.code(), Some(0));
    let human_stdout = String::from_utf8(human.stdout).expect("utf8");
    let human_stderr = String::from_utf8(human.stderr).expect("utf8");
    assert!(human_stderr.is_empty(), "{human_stderr}");
    assert!(
        human_stdout.contains("macro_access_token_dev"),
        "{human_stdout}"
    );
    let human_private = verify_generated_artifacts(&human_out, "macro_access_token_dev");
    assert_no_private_key_leak(&human_stdout, &human_stderr, &human_private);

    let json_dir = TempDir::new("dev_json");
    let json_out = json_dir.path().join("keys");
    let json_run = Command::new(BIN)
        .args(["--env", "dev", "--json", "--output-dir"])
        .arg(&json_out)
        .stdin(Stdio::null())
        .output()
        .expect("run dev json");
    assert_eq!(json_run.status.code(), Some(0));
    let json_stdout = String::from_utf8(json_run.stdout).expect("utf8");
    let json_stderr = String::from_utf8(json_run.stderr).expect("utf8");
    assert!(json_stderr.is_empty(), "{json_stderr}");
    assert!(json_stdout.ends_with('\n'), "{json_stdout}");
    assert_eq!(json_stdout.lines().count(), 1, "{json_stdout}");

    let payload: serde_json::Value = serde_json::from_str(&json_stdout).expect("valid stdout JSON");
    assert_eq!(payload["environment"], "dev");
    assert_eq!(payload["kid"], "macro_access_token_dev");
    assert_eq!(payload["alg"], "RS256");
    assert_eq!(payload["kty"], "RSA");
    assert_eq!(
        payload["private_key_path"],
        json_out.join("private.pem").to_string_lossy().as_ref()
    );
    assert_eq!(
        payload["public_key_path"],
        json_out.join("public.pem").to_string_lossy().as_ref()
    );
    assert_eq!(
        payload["jwks_path"],
        json_out.join("jwks.json").to_string_lossy().as_ref()
    );

    let json_private = verify_generated_artifacts(&json_out, "macro_access_token_dev");
    assert_no_private_key_leak(&json_stdout, &json_stderr, &json_private);
}

#[test]
fn overwrite_policy_refuses_without_overwrite_or_yes_and_succeeds_with_both() {
    let dir = TempDir::new("overwrite");
    let private_path = dir.path().join("private.pem");
    let public_path = dir.path().join("public.pem");
    let jwks_path = dir.path().join("jwks.json");

    fs::write(&private_path, "existing-private").expect("seed private");
    fs::write(&public_path, "existing-public").expect("seed public");
    fs::write(&jwks_path, "existing-jwks").expect("seed jwks");

    #[cfg(unix)]
    fs::set_permissions(&private_path, fs::Permissions::from_mode(0o644)).expect("set loose mode");

    // Existing files without --overwrite (even with --yes) must refuse with exit 3.
    let refused_no_overwrite = Command::new(BIN)
        .args(["--env", "dev", "--yes", "--output-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("run existing without --overwrite");
    assert_eq!(refused_no_overwrite.status.code(), Some(3));
    assert!(refused_no_overwrite.stdout.is_empty());
    let stderr = String::from_utf8(refused_no_overwrite.stderr).expect("utf8");
    assert!(stderr.contains("generate_keys refused:"), "{stderr}");
    assert_eq!(
        fs::read_to_string(&private_path).expect("read private"),
        "existing-private"
    );

    // --overwrite on non-TTY without --yes must refuse with exit 3 and keep existing files intact.
    let refused_no_yes = Command::new(BIN)
        .args(["--env", "dev", "--overwrite", "--output-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("run --overwrite without --yes");
    assert_eq!(refused_no_yes.status.code(), Some(3));
    assert!(refused_no_yes.stdout.is_empty());
    let stderr = String::from_utf8(refused_no_yes.stderr).expect("utf8");
    assert!(stderr.contains("generate_keys refused:"), "{stderr}");
    assert_eq!(
        fs::read_to_string(&private_path).expect("read private"),
        "existing-private"
    );
    assert_eq!(
        fs::read_to_string(&public_path).expect("read public"),
        "existing-public"
    );
    assert_eq!(
        fs::read_to_string(&jwks_path).expect("read jwks"),
        "existing-jwks"
    );

    // --overwrite --yes succeeds and replaces all files with 0600 private.pem.
    let succeeded = Command::new(BIN)
        .args(["--env", "dev", "--overwrite", "--yes", "--output-dir"])
        .arg(dir.path())
        .stdin(Stdio::null())
        .output()
        .expect("run --overwrite --yes");
    assert_eq!(succeeded.status.code(), Some(0));
    let stdout = String::from_utf8(succeeded.stdout).expect("utf8");
    let stderr = String::from_utf8(succeeded.stderr).expect("utf8");
    assert!(stderr.is_empty(), "{stderr}");
    let private_pem = verify_generated_artifacts(dir.path(), "macro_access_token_dev");
    assert_no_private_key_leak(&stdout, &stderr, &private_pem);
}

#[test]
fn prod_requires_confirmation_on_non_tty_and_succeeds_with_yes() {
    let dir = TempDir::new("prod");
    let out = dir.path().join("keys");

    let refused = Command::new(BIN)
        .args(["--env", "prod", "--output-dir"])
        .arg(&out)
        .stdin(Stdio::null())
        .output()
        .expect("run prod without --yes");
    assert_eq!(refused.status.code(), Some(3));
    assert!(refused.stdout.is_empty());
    let stderr = String::from_utf8(refused.stderr).expect("utf8");
    assert!(stderr.contains("macro_access_token_prod"), "{stderr}");
    assert!(stderr.contains("generate_keys refused:"), "{stderr}");
    assert!(!out.exists());

    let confirmed = Command::new(BIN)
        .args(["--env", "prod", "--yes", "--json", "--output-dir"])
        .arg(&out)
        .stdin(Stdio::null())
        .output()
        .expect("run prod with --yes");
    assert_eq!(confirmed.status.code(), Some(0));
    let stdout = String::from_utf8(confirmed.stdout).expect("utf8");
    let stderr = String::from_utf8(confirmed.stderr).expect("utf8");
    assert!(stderr.is_empty(), "{stderr}");

    let payload: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(payload["environment"], "prod");
    assert_eq!(payload["kid"], "macro_access_token_prod");
    assert_eq!(payload["alg"], "RS256");
    assert_eq!(payload["kty"], "RSA");

    let private_pem = verify_generated_artifacts(&out, "macro_access_token_prod");
    assert_no_private_key_leak(&stdout, &stderr, &private_pem);
}

#[cfg(unix)]
#[test]
fn refuses_symlink_target_paths_even_with_overwrite_and_yes() {
    let dir = TempDir::new("symlink");
    let victim = dir.path().join("victim.txt");
    fs::write(&victim, "keep-me").expect("seed victim");

    let out = dir.path().join("out");
    fs::create_dir_all(&out).expect("create out");
    symlink(&victim, out.join("private.pem")).expect("create symlink");

    let refused = Command::new(BIN)
        .args(["--env", "dev", "--overwrite", "--yes", "--output-dir"])
        .arg(&out)
        .stdin(Stdio::null())
        .output()
        .expect("run against symlink target");
    assert_eq!(refused.status.code(), Some(3));
    assert!(refused.stdout.is_empty());
    let stderr = String::from_utf8(refused.stderr).expect("utf8");
    assert!(stderr.contains("symlink"), "{stderr}");
    assert_eq!(
        fs::read_to_string(&victim).expect("victim intact"),
        "keep-me"
    );
}
