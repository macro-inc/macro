//! Type-check TypeScript programs with `deno check` against the SDK's
//! generated declarations, without running them, in a process a
//! [`Launcher`](super::launch::Launcher) starts for [`Profile::Check`].

use super::launch::{CHECK_CONFIG, IMPORT_MAP, Launcher, Layout, Profile, RunFile};
use super::{DenoEnvironment, read_bounded};
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, Diagnostic, Priority, SourceFile,
};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, time::Duration};

/// Longest a check may take, its launch included.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// Where Handlebars' declarations go under the declarations root: its own
/// (a global script) and a module importing `handlebars` resolves to.
const HANDLEBARS_TYPES: &str = "handlebars/types.d.ts";
const HANDLEBARS_MODULE: &str = "handlebars/index.d.ts";
const HANDLEBARS_MODULE_SOURCE: &str =
    "/// <reference path=\"./types.d.ts\" />\nexport default Handlebars;\n";
/// The SDK's root declaration, under the declarations root.
const SDK_MODULE: &str = "src/macro.d.ts";
/// Modules one check takes.
const MAX_FILES: usize = 40;
/// Largest file a check takes: the largest program an executor admits.
const MAX_SOURCE_BYTES: usize = 1024 * 1024;
/// Output a check may write before it is cut short.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// The checker's configuration. It skips checking declaration files: the
/// SDK's are generated from code that is checked where it is built, and
/// checking them again took about 40% of every check. Whether they still
/// check under this Deno is a test of their own.
const CONFIG: &str = r#"{"compilerOptions":{"skipLibCheck":true}}"#;
/// The host's declarations, written as a module rather than a `.d.ts` so
/// they are still checked. Not a name a program's file can take.
const DECLARATIONS: &str = "context.global.ts";

#[derive(Deserialize)]
struct SdkTypes {
    fingerprint: String,
    files: BTreeMap<String, String>,
    /// Handlebars' declarations, outside the fingerprint: routines can't
    /// import it.
    handlebars: String,
}

/// Write the SDK and Handlebars declarations and the checker's
/// configuration under `dir`; the SDK's fingerprint.
pub(super) fn write_types(dir: &Path) -> Result<String, rootcause::Report> {
    let sdk: SdkTypes = serde_json::from_str(code_mode_assets::SDK_TYPES)?;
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
            (CHECK_CONFIG, CONFIG),
        ]);
    for (path, text) in files {
        let relative = Path::new(path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(rootcause::report!("invalid SDK declaration path"));
        }
        let file = dir.join(relative);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, text)?;
    }
    Ok(sdk.fingerprint)
}

/// A program file's name: lowercase letters, digits and `_`, ending in `.ts`.
fn valid_name(name: &str) -> bool {
    name.strip_suffix(".ts").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    })
}

fn validate(files: &[SourceFile]) -> Result<(), CheckError> {
    if files.is_empty()
        || files.len() > MAX_FILES
        || files.iter().any(|file| {
            !valid_name(&file.name)
                || file.source.trim().is_empty()
                || file.source.len() > MAX_SOURCE_BYTES
        })
    {
        return Err(CheckError::InvalidSource);
    }
    Ok(())
}

/// The check's import map: `imports` resolved to the declarations, and every
/// file URL outside the check and the declarations to a root that doesn't
/// exist, so the checker can't read (and quote in a diagnostic) any other
/// file, whatever the source imports or references.
fn import_map(
    imports: &std::collections::BTreeSet<String>,
    check_url: &str,
    types_url: &str,
) -> Result<String, CheckError> {
    let mut map = BTreeMap::from([
        ("file:///".to_owned(), "file:///unavailable/".to_owned()),
        (check_url.to_owned(), check_url.to_owned()),
        (types_url.to_owned(), types_url.to_owned()),
    ]);
    for import in imports {
        let target = match import.as_str() {
            "@macro-inc/sdk" => SDK_MODULE,
            "handlebars" => HANDLEBARS_MODULE,
            _ => return Err(CheckError::InvalidSource),
        };
        map.insert(import.clone(), format!("{types_url}{target}"));
    }
    Ok(serde_json::json!({ "imports": map }).to_string())
}

impl<L: Launcher> DenoEnvironment<L> {
    /// Type-check `request`'s files in a fresh check process.
    #[tracing::instrument(
        name = "code_execution.check",
        skip_all,
        fields(
            files = request.files.len() as i64,
            source_bytes = request.files.iter().map(|file| file.source.len()).sum::<usize>() as i64,
            imports = ?request.imports,
            waited_ms = tracing::field::Empty,
            diagnostics = tracing::field::Empty,
            outcome = tracing::field::Empty,
        ),
        err
    )]
    pub(super) async fn check_files(
        &self,
        request: CheckRequest,
    ) -> Result<CheckReport, CheckError> {
        let span = tracing::Span::current();
        if let Err(error) = validate(&request.files) {
            span.record("outcome", "invalid");
            return Err(error);
        }
        let queued = tokio::time::Instant::now();
        let checked = tokio::time::timeout(CHECK_TIMEOUT, async {
            let mut launched = self
                .launcher
                .launch(Profile::Check, Priority::Attended, None)
                .await
                .map_err(|error| match error {
                    super::launch::LaunchError::Busy => CheckError::Busy,
                    super::launch::LaunchError::Unavailable => CheckError::Unavailable,
                    super::launch::LaunchError::Internal(report) => {
                        tracing::error!(error = ?report, "could not launch a type check");
                        CheckError::Internal
                    }
                })?;
            span.record("waited_ms", queued.elapsed().as_millis() as i64);
            let checked = self.check_in(launched.as_mut(), request).await;
            let report = launched.finish().await;
            let (output, check_url, types_url) = checked?;
            if report.usage.exit_code == Some(0) {
                return Ok(Vec::new());
            }
            let diagnostics = diagnostics(&output, &check_url, &types_url);
            if diagnostics.is_empty() {
                tracing::warn!(
                    process.exit_code = report.usage.exit_code,
                    process.signal = report.usage.signal,
                    "type checker failed without diagnostics"
                );
                return Err(CheckError::Internal);
            }
            Ok(diagnostics)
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
        Ok(CheckReport {
            diagnostics: checked,
            fingerprint: self.fingerprint.clone(),
        })
    }

    /// Start the check in `launched` and read what it wrote: its output and
    /// the URLs of its files and declarations, which diagnostics drop.
    async fn check_in(
        &self,
        launched: &mut dyn super::launch::Launched,
        request: CheckRequest,
    ) -> Result<(String, String, String), CheckError> {
        let layout: Layout = launched.layout().clone();
        let types = layout.types_dir.as_deref().ok_or(CheckError::Internal)?;
        let check_url = directory_url(&layout.run_dir)?;
        let types_url = directory_url(types)?;
        let map = import_map(&request.imports, &check_url, &types_url)?;
        let mut names: Vec<String> = request.files.iter().map(|file| file.name.clone()).collect();
        names.push(DECLARATIONS.to_owned());
        let mut files: Vec<RunFile> = request
            .files
            .into_iter()
            .map(|file| RunFile {
                name: file.name,
                contents: file.source,
            })
            .collect();
        files.push(RunFile {
            name: DECLARATIONS.to_owned(),
            contents: request.declarations,
        });
        files.push(RunFile {
            name: IMPORT_MAP.to_owned(),
            contents: map,
        });
        let io = launched
            .start(files, Vec::new(), Some(names))
            .await
            .map_err(|error| {
                tracing::error!(error = %error, "could not start a type check");
                CheckError::Internal
            })?;
        let (stdout, stderr) = tokio::join!(
            read_bounded(io.stdout, MAX_OUTPUT_BYTES),
            read_bounded(io.stderr, MAX_OUTPUT_BYTES)
        );
        let mut output = stderr.map_err(|_| CheckError::Internal)?;
        // Problems are on stderr; anything on stdout is kept for parsing too.
        output.push_str("\n\n");
        output.push_str(&stdout.map_err(|_| CheckError::Internal)?);
        Ok((output, check_url, types_url))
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

fn directory_url(path: &Path) -> Result<String, CheckError> {
    let url = url::Url::from_directory_path(path).map_err(|()| CheckError::Internal)?;
    Ok(url.to_string())
}

#[cfg(test)]
mod test;
