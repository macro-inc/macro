use super::*;

use std::ffi::OsStr;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt as _;

use rsa::pkcs8::DecodePublicKey as _;

#[test]
fn outcome_maps_to_documented_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Generated), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn output_dir_rejects_empty_and_nul_bytes() {
    assert_eq!(OutputDir::parse(OsStr::new("")), Err(OutputDirError::Empty));
    assert_eq!(
        OutputDir::parse(OsStr::new("bad\0dir")),
        Err(OutputDirError::ContainsNul)
    );

    #[cfg(unix)]
    assert_eq!(
        OutputDir::parse(OsStr::from_bytes(b"prefix\0suffix")),
        Err(OutputDirError::ContainsNul)
    );

    let dir = OutputDir::parse(OsStr::new("./custom/keys")).expect("valid output dir");
    assert_eq!(dir.as_path(), Path::new("./custom/keys"));
    let paths = dir.target_paths();
    assert_eq!(
        paths.private_key,
        PathBuf::from("./custom/keys/private.pem")
    );
    assert_eq!(paths.public_key, PathBuf::from("./custom/keys/public.pem"));
    assert_eq!(paths.jwks, PathBuf::from("./custom/keys/jwks.json"));
}

#[test]
fn key_id_matches_environment_convention() {
    assert_eq!(key_id(Environment::Local), "macro_access_token_local");
    assert_eq!(key_id(Environment::Develop), "macro_access_token_dev");
    assert_eq!(key_id(Environment::Production), "macro_access_token_prod");
}

#[test]
fn generated_bundle_produces_valid_pkcs1_pkcs8_and_jwks_with_redacted_debug() {
    let bundle = generate_key_bundle(Environment::Develop).expect("generate RSA-2048 bundle");

    assert_eq!(bundle.kid, "macro_access_token_dev");
    assert!(!bundle.private_pem.as_str().contains('\r'));
    let private_first_line = bundle
        .private_pem
        .as_str()
        .lines()
        .next()
        .expect("private PEM header");
    let private_body_line = bundle
        .private_pem
        .as_str()
        .lines()
        .nth(1)
        .expect("private PEM body");
    assert_eq!(
        private_first_line,
        ["-----BEGIN ", "RSA PRIVATE KEY-----"].concat()
    );
    assert!(
        bundle
            .private_pem
            .as_str()
            .contains(&["-----END ", "RSA PRIVATE KEY-----"].concat())
    );
    assert!(
        bundle
            .public_pem
            .starts_with("-----BEGIN PUBLIC KEY-----\n")
    );
    assert!(bundle.public_pem.contains("-----END PUBLIC KEY-----"));

    // Debug output must redact private key material.
    let debug_output = format!("{bundle:?}");
    assert!(debug_output.contains("[REDACTED]"), "{debug_output}");
    assert!(!debug_output.contains(private_first_line), "{debug_output}");
    assert!(!debug_output.contains(private_body_line), "{debug_output}");

    // Round-trip both PEM encodings and verify JWKS modulus/exponent match.
    let parsed_private =
        RsaPrivateKey::from_pkcs1_pem(bundle.private_pem.as_str()).expect("valid PKCS#1 PEM");
    let parsed_public =
        rsa::RsaPublicKey::from_public_key_pem(&bundle.public_pem).expect("valid PKCS#8 PEM");
    assert_eq!(parsed_private.to_public_key(), parsed_public);
    assert_eq!(parsed_public.size() * 8, RSA_KEY_BITS);

    let jwks: JwksDocument = serde_json::from_str(&bundle.jwks_json).expect("valid JWKS JSON");
    assert_eq!(jwks.keys.len(), 1);
    let jwk = &jwks.keys[0];
    assert_eq!(jwk.kty, "RSA");
    assert_eq!(jwk.key_use, "sig");
    assert_eq!(jwk.kid, "macro_access_token_dev");
    assert_eq!(jwk.alg, "RS256");
    assert_eq!(
        URL_SAFE_NO_PAD.decode(&jwk.n).expect("valid base64url n"),
        parsed_public.n().to_bytes_be()
    );
    assert_eq!(
        URL_SAFE_NO_PAD.decode(&jwk.e).expect("valid base64url e"),
        parsed_public.e().to_bytes_be()
    );

    // Report JSON must contain metadata and paths and never private key material.
    let dir = OutputDir::parse(OsStr::new("./output")).expect("valid dir");
    let report = GeneratedKeyReport::new(&bundle, dir.target_paths());
    let report_json = serde_json::to_string(&report).expect("serialize report");
    let value: serde_json::Value = serde_json::from_str(&report_json).expect("parse report JSON");
    assert_eq!(value["environment"], "dev");
    assert_eq!(value["kid"], "macro_access_token_dev");
    assert_eq!(value["alg"], "RS256");
    assert_eq!(value["kty"], "RSA");
    assert_eq!(value["private_key_path"], "./output/private.pem");
    assert_eq!(value["public_key_path"], "./output/public.pem");
    assert_eq!(value["jwks_path"], "./output/jwks.json");
    assert!(!report_json.contains(private_first_line));
    assert!(!report_json.contains(private_body_line));
}

#[test]
fn evaluate_preconditions_enforces_symlink_overwrite_and_prod_policy() {
    let dir = OutputDir::parse(OsStr::new("./output")).expect("valid dir");

    // Symlinks are always refused, even with --overwrite.
    let symlink_refusal = evaluate_preconditions(
        Environment::Develop,
        &dir,
        true,
        TargetInspection {
            existing_files: vec![],
            symlink_targets: vec![PathBuf::from("./output/private.pem")],
        },
    )
    .expect_err("symlinks must be refused");
    assert!(matches!(symlink_refusal, Refusal::SymlinkTargets(_)));

    // Existing files without --overwrite are refused.
    let existing_refusal = evaluate_preconditions(
        Environment::Develop,
        &dir,
        false,
        TargetInspection {
            existing_files: vec![PathBuf::from("./output/jwks.json")],
            symlink_targets: vec![],
        },
    )
    .expect_err("existing files without overwrite must be refused");
    assert!(matches!(existing_refusal, Refusal::ExistingFiles(_)));

    // Existing files with --overwrite require confirmation.
    let overwrite_plan = evaluate_preconditions(
        Environment::Develop,
        &dir,
        true,
        TargetInspection {
            existing_files: vec![PathBuf::from("./output/private.pem")],
            symlink_targets: vec![],
        },
    )
    .expect("overwrite allowed with confirmation");
    assert!(overwrite_plan.is_required());

    // Fresh dev directory requires no confirmation.
    let fresh_dev_plan = evaluate_preconditions(
        Environment::Develop,
        &dir,
        false,
        TargetInspection::default(),
    )
    .expect("fresh dev allowed");
    assert!(!fresh_dev_plan.is_required());

    // Fresh prod directory still requires confirmation.
    let fresh_prod_plan = evaluate_preconditions(
        Environment::Production,
        &dir,
        false,
        TargetInspection::default(),
    )
    .expect("fresh prod allowed with confirmation");
    assert!(fresh_prod_plan.is_required());
}
