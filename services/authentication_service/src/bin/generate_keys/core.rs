//! Pure domain types, RSA/JWKS key generation, safety policy, and storage port.

#[cfg(test)]
mod test;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use macro_env::Environment;
use rootcause::{Report, report};
use rsa::{
    RsaPrivateKey,
    pkcs1::{DecodeRsaPrivateKey as _, EncodeRsaPrivateKey as _, LineEnding as Pkcs1LineEnding},
    pkcs8::{EncodePublicKey as _, LineEnding as Pkcs8LineEnding},
    rand_core::OsRng,
    traits::PublicKeyParts as _,
};
use serde::{Deserialize, Serialize, Serializer};
use thiserror::Error;
use zeroize::Zeroizing;

pub(crate) const RSA_KEY_BITS: usize = 2048;
pub(crate) const KEY_TYPE: &str = "RSA";
pub(crate) const KEY_USE: &str = "sig";
pub(crate) const KEY_ALGORITHM: &str = "RS256";
pub(crate) const PRIVATE_KEY_FILENAME: &str = "private.pem";
pub(crate) const PUBLIC_KEY_FILENAME: &str = "public.pem";
pub(crate) const JWKS_FILENAME: &str = "jwks.json";
pub(crate) const DEFAULT_OUTPUT_DIR: &str = "./output";

/// Exhaustive process outcome mapped to documented exit codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Keypair and JWKS were generated and written successfully (exit 0).
    Generated,
    /// Operation was refused by safety policy or operator confirmation (exit 3).
    Refused,
    /// Operational failure during key generation or file I/O (exit 1).
    Failed,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Generated => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}

/// Validation failure when constructing [`OutputDir`].
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub(crate) enum OutputDirError {
    #[error("output directory must not be empty")]
    Empty,
    #[error("output directory must not contain NUL bytes")]
    ContainsNul,
}

/// Validated, non-empty output directory path containing no NUL bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OutputDir(PathBuf);

impl OutputDir {
    pub(crate) fn parse(raw: &OsStr) -> Result<Self, OutputDirError> {
        if raw.is_empty() {
            return Err(OutputDirError::Empty);
        }

        if raw.as_encoded_bytes().contains(&0) {
            return Err(OutputDirError::ContainsNul);
        }

        Ok(Self(PathBuf::from(raw)))
    }

    pub(crate) fn as_path(&self) -> &Path {
        self.0.as_path()
    }

    pub(crate) fn target_paths(&self) -> OutputFilePaths {
        OutputFilePaths {
            private_key: self.0.join(PRIVATE_KEY_FILENAME),
            public_key: self.0.join(PUBLIC_KEY_FILENAME),
            jwks: self.0.join(JWKS_FILENAME),
        }
    }
}

impl TryFrom<OsString> for OutputDir {
    type Error = OutputDirError;

    fn try_from(value: OsString) -> Result<Self, Self::Error> {
        Self::parse(value.as_os_str())
    }
}

/// Resolved output file paths inside an [`OutputDir`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OutputFilePaths {
    pub(crate) private_key: PathBuf,
    pub(crate) public_key: PathBuf,
    pub(crate) jwks: PathBuf,
}

impl OutputFilePaths {
    pub(crate) fn all(&self) -> [&Path; 3] {
        [
            self.private_key.as_path(),
            self.public_key.as_path(),
            self.jwks.as_path(),
        ]
    }
}

/// Returns the canonical `kid` for Macro access tokens in `environment`.
pub(crate) fn key_id(environment: Environment) -> &'static str {
    match environment {
        Environment::Local => "macro_access_token_local",
        Environment::Develop => "macro_access_token_dev",
        Environment::Production => "macro_access_token_prod",
    }
}

/// Zeroized PKCS#1 private key PEM whose `Debug` output is redacted and which
/// intentionally does not implement `Display` or `Serialize`.
pub(crate) struct PrivateKeyPem(Zeroizing<String>);

impl PrivateKeyPem {
    pub(crate) fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    pub(crate) fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for PrivateKeyPem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateKeyPem([REDACTED])")
    }
}

/// Public RSA JWK entry serialized inside `jwks.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PublicJwk {
    pub(crate) kty: String,
    #[serde(rename = "use")]
    pub(crate) key_use: String,
    pub(crate) kid: String,
    pub(crate) n: String,
    pub(crate) e: String,
    pub(crate) alg: String,
}

/// JWKS document written to `jwks.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JwksDocument {
    pub(crate) keys: Vec<PublicJwk>,
}

/// In-memory generated keypair and encoded artifacts ready for persistence.
#[derive(Debug)]
pub(crate) struct GeneratedKeyBundle {
    pub(crate) environment: Environment,
    pub(crate) kid: &'static str,
    pub(crate) private_pem: PrivateKeyPem,
    pub(crate) public_pem: String,
    pub(crate) jwks_json: String,
}

/// Non-secret metadata reported to stdout (human or `--json`) after persistence.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct GeneratedKeyReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) kid: &'static str,
    pub(crate) alg: &'static str,
    pub(crate) kty: &'static str,
    #[serde(serialize_with = "serialize_path")]
    pub(crate) private_key_path: PathBuf,
    #[serde(serialize_with = "serialize_path")]
    pub(crate) public_key_path: PathBuf,
    #[serde(serialize_with = "serialize_path")]
    pub(crate) jwks_path: PathBuf,
}

impl GeneratedKeyReport {
    pub(crate) fn new(bundle: &GeneratedKeyBundle, paths: OutputFilePaths) -> Self {
        Self {
            environment: bundle.environment,
            kid: bundle.kid,
            alg: KEY_ALGORITHM,
            kty: KEY_TYPE,
            private_key_path: paths.private_key,
            public_key_path: paths.public_key,
            jwks_path: paths.jwks,
        }
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

fn serialize_path<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&path.to_string_lossy())
}

/// Generate a fresh 2048-bit RSA keypair and its PEM/JWKS artifacts in memory.
pub(crate) fn generate_key_bundle(environment: Environment) -> Result<GeneratedKeyBundle, Report> {
    let mut rng = OsRng;
    let private_key = RsaPrivateKey::new(&mut rng, RSA_KEY_BITS)
        .map_err(|_| report!("unable to generate 2048-bit RSA private key"))?;

    build_key_bundle(environment, &private_key)
}

/// Encode an RSA private key into PKCS#1 private PEM, PKCS#8 public PEM, and
/// RS256 JWKS JSON, performing in-memory PKCS#1 round-trip validation with zero
/// disk I/O.
pub(crate) fn build_key_bundle(
    environment: Environment,
    private_key: &RsaPrivateKey,
) -> Result<GeneratedKeyBundle, Report> {
    let private_pem = PrivateKeyPem(
        private_key
            .to_pkcs1_pem(Pkcs1LineEnding::LF)
            .map_err(|_| report!("unable to encode RSA private key as PKCS#1 PEM"))?,
    );

    let expected_public_key = private_key.to_public_key();
    let public_pem = expected_public_key
        .to_public_key_pem(Pkcs8LineEnding::LF)
        .map_err(|_| report!("unable to encode RSA public key as PKCS#8 PEM"))?;

    // Validate the PKCS#1 PEM in memory rather than writing and re-reading from disk.
    let parsed_private_key = RsaPrivateKey::from_pkcs1_pem(private_pem.as_str())
        .map_err(|_| report!("generated PKCS#1 private key PEM failed in-memory validation"))?;
    let parsed_public_key = parsed_private_key.to_public_key();

    if parsed_public_key != expected_public_key {
        return Err(report!(
            "round-tripped PKCS#1 private key did not match generated public key"
        ));
    }

    let n_b64 = URL_SAFE_NO_PAD.encode(parsed_public_key.n().to_bytes_be());
    let e_b64 = URL_SAFE_NO_PAD.encode(parsed_public_key.e().to_bytes_be());
    let kid = key_id(environment);

    let jwks = JwksDocument {
        keys: vec![PublicJwk {
            kty: KEY_TYPE.to_owned(),
            key_use: KEY_USE.to_owned(),
            kid: kid.to_owned(),
            n: n_b64,
            e: e_b64,
            alg: KEY_ALGORITHM.to_owned(),
        }],
    };

    let jwks_json = serde_json::to_string_pretty(&jwks)
        .map_err(|err| report!("unable to encode JWKS: {err}"))?;

    Ok(GeneratedKeyBundle {
        environment,
        kid,
        private_pem,
        public_pem,
        jwks_json,
    })
}

/// Snapshot of existing files and symlinks at the target output paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TargetInspection {
    pub(crate) existing_files: Vec<PathBuf>,
    pub(crate) symlink_targets: Vec<PathBuf>,
}

/// Operator safety check plan evaluated before writing or generating keys.
#[derive(Clone, Debug)]
pub(crate) struct ConfirmationPlan {
    pub(crate) environment: Environment,
    pub(crate) output_dir: PathBuf,
    pub(crate) existing_files: Vec<PathBuf>,
}

impl ConfirmationPlan {
    /// Confirmation is required when generating production keys or replacing
    /// existing target files.
    pub(crate) fn is_required(&self) -> bool {
        matches!(self.environment, Environment::Production) || !self.existing_files.is_empty()
    }
}

/// Policy or operator confirmation refusal (mapped to exit code 3).
#[derive(Clone, Debug, Error)]
pub(crate) enum Refusal {
    #[error("refusing to write through symlink target(s): {}", format_paths(.0))]
    SymlinkTargets(Vec<PathBuf>),
    #[error(
        "target file(s) already exist: {} (pass --overwrite to replace or choose another --output-dir)",
        format_paths(.0)
    )]
    ExistingFiles(Vec<PathBuf>),
    #[error(
        "interactive confirmation required to {}; re-run interactively or pass --yes",
        confirmation_scope(*environment, existing_files)
    )]
    NonInteractiveConfirmationRequired {
        environment: Environment,
        existing_files: Vec<PathBuf>,
    },
    #[error(
        "confirmation was not received to {}; no files were written",
        confirmation_scope(*environment, existing_files)
    )]
    ConfirmationDenied {
        environment: Environment,
        existing_files: Vec<PathBuf>,
    },
}

/// Evaluate pre-write safety rules against an inspected target directory.
pub(crate) fn evaluate_preconditions(
    environment: Environment,
    output_dir: &OutputDir,
    overwrite: bool,
    inspection: TargetInspection,
) -> Result<ConfirmationPlan, Refusal> {
    if !inspection.symlink_targets.is_empty() {
        return Err(Refusal::SymlinkTargets(inspection.symlink_targets));
    }

    if !inspection.existing_files.is_empty() && !overwrite {
        return Err(Refusal::ExistingFiles(inspection.existing_files));
    }

    Ok(ConfirmationPlan {
        environment,
        output_dir: output_dir.as_path().to_path_buf(),
        existing_files: inspection.existing_files,
    })
}

/// Errors returned by a [`KeyOutputStore`] adapter.
#[derive(Debug, Error)]
pub(crate) enum StoreError {
    #[error("refusing to write through symlink target(s): {}", format_paths(.0))]
    SymlinkTargets(Vec<PathBuf>),
    #[error("target file(s) already exist: {}", format_paths(.0))]
    ExistingFiles(Vec<PathBuf>),
    #[error("{0}")]
    Io(Report),
}

/// Narrow outbound port for inspecting and persisting generated key artifacts.
pub(crate) trait KeyOutputStore {
    fn inspect(&self, output_dir: &OutputDir) -> Result<TargetInspection, StoreError>;

    fn write_bundle(
        &self,
        output_dir: &OutputDir,
        bundle: &GeneratedKeyBundle,
        overwrite: bool,
    ) -> Result<OutputFilePaths, StoreError>;
}

fn format_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn confirmation_scope(environment: Environment, existing_files: &[PathBuf]) -> String {
    match (
        matches!(environment, Environment::Production),
        existing_files.is_empty(),
    ) {
        (true, true) => "generate production signing keys".to_owned(),
        (true, false) => "generate production signing keys and overwrite existing files".to_owned(),
        (false, false) => "overwrite existing key files".to_owned(),
        (false, true) => "generate signing keys".to_owned(),
    }
}
