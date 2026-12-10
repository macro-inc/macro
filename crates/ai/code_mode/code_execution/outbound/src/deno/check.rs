//! Type-check TypeScript programs with `deno check` against the SDK's
//! generated declarations, without running them.

use async_trait::async_trait;
use code_execution_core::*;
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf, process::Stdio, sync::Arc, time::Duration};
use tokio::{process::Command, sync::Semaphore};

/// Longest a check may take, including waiting for a slot.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Where Handlebars' declarations go under the declarations root: its own
/// (a global script) and a module importing `handlebars` resolves to.
const HANDLEBARS_TYPES: &str = "handlebars/types.d.ts";
const HANDLEBARS_MODULE: &str = "handlebars/index.d.ts";
const HANDLEBARS_MODULE_SOURCE: &str =
    "/// <reference path=\"./types.d.ts\" />\nexport default Handlebars;\n";
/// Modules one check takes.
const MAX_FILES: usize = 40;
/// The checker's configuration. It skips checking declaration files: the
/// SDK's are generated from code that is checked where it is built, and
/// checking them again took about 40% of every check. Whether they still
/// check under this Deno is a test of their own.
const CONFIG: &str = r#"{"compilerOptions":{"skipLibCheck":true}}"#;
/// The host's declarations, written as a module rather than a `.d.ts` so
/// they are still checked. Not a name a program's file can take.
const DECLARATIONS: &str = "context.global.ts";
/// Nothing a check reads comes from outside the files it is given.
const OFFLINE: [&str; 4] = [
    "--no-lock",
    "--no-remote",
    "--no-npm",
    "--unstable-sloppy-imports",
];

/// Checks with the pinned Deno against declarations written once at startup.
pub struct DenoChecker {
    binary: PathBuf,
    root: PathBuf,
    types: PathBuf,
    config: PathBuf,
    fingerprint: String,
    /// Checks running or waiting for a slot; one more is refused as busy.
    admitted: Arc<Semaphore>,
    slots: Arc<Semaphore>,
    /// Fixed per-slot check directories (`slot-0`, `slot-1`, ...) reused across
    /// checks so Deno's `DENO_DIR` type-check cache stays hot across the SDK's
    /// `.d.ts` files instead of busting on a random tempdir per call. Every
    /// slot is wiped clean before and after each check so zero user source ever
    /// persists across runs.
    slot_dirs: Arc<std::sync::Mutex<Vec<PathBuf>>>,
    max_source_bytes: usize,
}

/// Exclusive lease on one fixed slot directory; wipes all files on drop and
/// returns the slot to the pool.
struct SlotDirGuard {
    path: PathBuf,
    pool: Arc<std::sync::Mutex<Vec<PathBuf>>>,
}

impl SlotDirGuard {
    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for SlotDirGuard {
    fn drop(&mut self) {
        let path = std::mem::take(&mut self.path);
        if !path.as_os_str().is_empty() {
            let _ = clean_slot_dir(&path);
            let mut pool = self
                .pool
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            pool.push(path);
        }
    }
}

fn clean_slot_dir(dir: &std::path::Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct SdkTypes {
    fingerprint: String,
    files: BTreeMap<String, String>,
    /// Handlebars' declarations, outside the fingerprint: routines can't
    /// import it.
    handlebars: String,
}

impl DenoChecker {
    /// Validate the runtime and write the SDK declarations under `scratch`.
    /// `concurrency` checks run at once; each is a type checker in its own
    /// process. Up to `max_queued` more wait for a slot; past that a check
    /// fails as busy at once.
    #[tracing::instrument(skip_all, err)]
    pub async fn new(
        binary: PathBuf,
        scratch: PathBuf,
        concurrency: usize,
        max_queued: usize,
        max_source_bytes: usize,
    ) -> Result<Self, rootcause::Report> {
        let binary = super::pinned_deno(binary).await?;
        tokio::fs::create_dir_all(&scratch).await?;
        let root = tokio::fs::canonicalize(scratch).await?;
        let sdk: SdkTypes = serde_json::from_str(code_mode_assets::SDK_TYPES)?;
        let types = root.join("types");
        if sdk
            .files
            .keys()
            .any(|path| path == HANDLEBARS_TYPES || path == HANDLEBARS_MODULE)
        {
            return Err(rootcause::report!("SDK declarations overlap Handlebars'"));
        }
        let files = sdk
            .files
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .chain([
                (HANDLEBARS_TYPES, sdk.handlebars.as_str()),
                (HANDLEBARS_MODULE, HANDLEBARS_MODULE_SOURCE),
            ]);
        for (path, text) in files {
            let relative = std::path::Path::new(path);
            if relative.is_absolute()
                || relative
                    .components()
                    .any(|part| !matches!(part, std::path::Component::Normal(_)))
            {
                return Err(rootcause::report!("invalid SDK declaration path"));
            }
            let file = types.join(relative);
            if let Some(parent) = file.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(file, text).await?;
        }
        tokio::fs::create_dir_all(root.join("cache")).await?;
        let slot_count = concurrency.max(1);
        let mut slot_dirs = Vec::with_capacity(slot_count);
        for index in 0..slot_count {
            let dir = root.join(format!("slot-{index}"));
            tokio::fs::create_dir_all(&dir).await?;
            clean_slot_dir(&dir)?;
            slot_dirs.push(dir);
        }
        let config = root.join("check.json");
        tokio::fs::write(&config, CONFIG).await?;
        Ok(Self {
            binary,
            root,
            types,
            config,
            fingerprint: sdk.fingerprint,
            admitted: Arc::new(Semaphore::new(slot_count + max_queued)),
            slots: Arc::new(Semaphore::new(slot_count)),
            slot_dirs: Arc::new(std::sync::Mutex::new(slot_dirs)),
            max_source_bytes,
        })
    }

    /// Pre-warm Deno's `DENO_DIR` type-check cache against the SDK declarations
    /// so the very first `ExecuteCode` call hits the warm cache.
    pub async fn warm_cache(&self) {
        let warmup = [SourceFile {
            name: "main.ts".to_owned(),
            source: "import { Macro } from '@macro-inc/sdk';\nexport async function main({ macro }: { macro: Macro }) { return { data: Boolean(macro) }; }\n".to_owned(),
        }];
        match self.check_files(&warmup, "", ProgramImports::Sdk).await {
            Ok(diagnostics) if diagnostics.is_empty() => {}
            Ok(diagnostics) => {
                tracing::warn!(
                    diagnostics = diagnostics.len(),
                    "Deno type-checker cache warmup produced diagnostics"
                );
            }
            Err(error) => {
                tracing::warn!(?error, "Deno type-checker cache warmup failed");
            }
        }
    }

    async fn run(
        &self,
        check: &std::path::Path,
        files: &[SourceFile],
        declarations: &str,
        imports: ProgramImports,
    ) -> Result<Vec<Diagnostic>, CheckError> {
        clean_slot_dir(check).map_err(internal)?;
        for file in files {
            tokio::fs::write(check.join(&file.name), &file.source)
                .await
                .map_err(internal)?;
        }
        tokio::fs::write(check.join(DECLARATIONS), declarations)
            .await
            .map_err(internal)?;
        let check_url = directory_url(check)?;
        let types_url = directory_url(&self.types)?;
        // Every file URL outside the check and the declarations resolves to
        // a root that doesn't exist, so the checker can't read (and quote in
        // a diagnostic) any other file, whatever the source imports or
        // references.
        let mut map = BTreeMap::from([
            (
                "@macro-inc/sdk".to_owned(),
                format!("{types_url}src/macro.d.ts"),
            ),
            ("file:///".to_owned(), "file:///unavailable/".to_owned()),
            (check_url.clone(), check_url.clone()),
            (types_url.clone(), types_url.clone()),
        ]);
        match imports {
            ProgramImports::Sdk => {}
            ProgramImports::SdkAndHandlebars => {
                map.insert(
                    "handlebars".to_owned(),
                    format!("{types_url}{HANDLEBARS_MODULE}"),
                );
            }
        }
        let map = serde_json::json!({ "imports": map });
        tokio::fs::write(check.join("imports.json"), map.to_string())
            .await
            .map_err(internal)?;
        let mut config = std::ffi::OsString::from("--config=");
        config.push(&self.config);
        let output = Command::new(&self.binary)
            .env_clear()
            .env("DENO_DIR", self.root.join("cache"))
            .env("HOME", check)
            .env("TMPDIR", check)
            .env("DENO_NO_UPDATE_CHECK", "1")
            .env("NO_COLOR", "1")
            .current_dir(check)
            .args(["check", "--quiet"])
            .arg(config)
            .args(OFFLINE)
            .arg("--import-map=imports.json")
            .args(files.iter().map(|file| file.name.as_str()))
            .arg(DECLARATIONS)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .map_err(internal)?;
        if output.status.success() {
            return Ok(Vec::new());
        }
        let text = String::from_utf8_lossy(&output.stderr);
        let diagnostics = diagnostics(&text, &check_url, &types_url);
        if diagnostics.is_empty() {
            tracing::warn!("type checker failed without diagnostics");
            return Err(CheckError::Internal);
        }
        Ok(diagnostics)
    }
}

#[async_trait]
impl ProgramChecker for DenoChecker {
    fn sdk_fingerprint(&self) -> &str {
        &self.fingerprint
    }

    #[tracing::instrument(
        name = "code_execution.check",
        skip_all,
        fields(
            files = files.len() as i64,
            source_bytes = files.iter().map(|file| file.source.len()).sum::<usize>() as i64,
            imports = ?imports,
            waited_ms = tracing::field::Empty,
            check_ms = tracing::field::Empty,
            diagnostics = tracing::field::Empty,
            outcome = tracing::field::Empty,
        ),
        err
    )]
    async fn check_files(
        &self,
        files: &[SourceFile],
        declarations: &str,
        imports: ProgramImports,
    ) -> Result<Vec<Diagnostic>, CheckError> {
        let span = tracing::Span::current();
        let valid_name = |name: &str| {
            name.strip_suffix(".ts").is_some_and(|stem| {
                !stem.is_empty()
                    && stem
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
        };
        if files.is_empty()
            || files.len() > MAX_FILES
            || files.iter().any(|file| {
                !valid_name(&file.name)
                    || file.source.trim().is_empty()
                    || file.source.len() > self.max_source_bytes
            })
        {
            span.record("outcome", "invalid");
            return Err(CheckError::InvalidSource);
        }
        let Ok(_admitted) = self.admitted.try_acquire() else {
            span.record("outcome", "busy");
            return Err(CheckError::Busy);
        };
        let queued = tokio::time::Instant::now();
        let checked = tokio::time::timeout(CHECK_TIMEOUT, async {
            let _slot = self
                .slots
                .acquire()
                .await
                .map_err(|_| CheckError::Internal)?;
            span.record("waited_ms", queued.elapsed().as_millis() as i64);
            let slot_path = self
                .slot_dirs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop()
                .ok_or(CheckError::Internal)?;
            // Declared after `_slot` so `guard` drops first, wiping the slot
            // and returning it to `slot_dirs` before the semaphore permit is
            // released to the next waiter.
            let guard = SlotDirGuard {
                path: slot_path,
                pool: Arc::clone(&self.slot_dirs),
            };
            let check_started = tokio::time::Instant::now();
            let result = self.run(guard.path(), files, declarations, imports).await;
            span.record("check_ms", check_started.elapsed().as_millis() as i64);
            result
        })
        .await;
        let checked = match checked {
            Ok(Ok(diagnostics)) => diagnostics,
            Ok(Err(error)) => {
                span.record("outcome", "failed");
                return Err(error);
            }
            Err(_) => {
                span.record("outcome", "timed_out");
                return Err(CheckError::Busy);
            }
        };
        span.record("diagnostics", checked.len() as i64);
        span.record(
            "outcome",
            if checked.is_empty() {
                "passed"
            } else {
                "rejected"
            },
        );
        Ok(checked)
    }
}

/// `deno check` prints each problem as a block: `TS<code> [ERROR]: …`, the
/// offending line, a marker and `at <file>:<line>:<column>`. Resolution
/// problems are single `error: …` lines. Paths become the checked files'
/// names and `@macro-inc/sdk/…` so diagnostics name no host directory.
fn diagnostics(output: &str, check_url: &str, types_url: &str) -> Vec<Diagnostic> {
    output
        .split("\n\n")
        .map(str::trim)
        .filter(|block| {
            (block.starts_with("TS") && block.contains("[ERROR]"))
                || (block.starts_with("error: ")
                    && !block.starts_with("error: Type checking failed"))
        })
        .map(|block| {
            let message = block
                .replace(check_url, "")
                .replace(types_url, "@macro-inc/sdk/");
            Diagnostic {
                file: located_in(&message),
                message,
            }
        })
        .collect()
}

/// The checked file a diagnostic's `at <file>:<line>:<column>` names.
fn located_in(message: &str) -> Option<String> {
    let at = message
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("at "))?;
    let file = at.split(':').next()?;
    (file.ends_with(".ts") && !file.contains('/')).then(|| file.to_owned())
}

fn directory_url(path: &std::path::Path) -> Result<String, CheckError> {
    let url = url::Url::from_directory_path(path).map_err(|()| CheckError::Internal)?;
    Ok(url.to_string())
}

fn internal(_error: impl std::fmt::Display) -> CheckError {
    // Host paths and source stay out of infrastructure diagnostics.
    CheckError::Internal
}

#[cfg(test)]
mod test;
