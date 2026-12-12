use super::*;

const CONTEXT: &str = r#"import type { Macro } from '@macro-inc/sdk';
declare global {
  interface StepContext { macro: Macro; trigger: Record<string, unknown> }
}
"#;

/// The environment's checks, as a program's host asks for them.
struct Checker {
    environment: DenoEnvironment<super::super::direct::DirectLauncher>,
    types: std::path::PathBuf,
}

impl Checker {
    async fn check(
        &self,
        source: &str,
        declarations: &str,
        imports: &[&str],
    ) -> Result<Vec<Diagnostic>, CheckError> {
        self.check_files(
            &[SourceFile {
                name: "main.ts".into(),
                source: source.into(),
            }],
            declarations,
            imports,
        )
        .await
    }

    async fn check_files(
        &self,
        files: &[SourceFile],
        declarations: &str,
        imports: &[&str],
    ) -> Result<Vec<Diagnostic>, CheckError> {
        self.report(files, declarations, imports)
            .await
            .map(|report| report.diagnostics)
    }

    async fn report(
        &self,
        files: &[SourceFile],
        declarations: &str,
        imports: &[&str],
    ) -> Result<CheckReport, CheckError> {
        use code_execution_environment_core::ExecutionEnvironment as _;
        self.environment
            .check(CheckRequest {
                files: files.to_vec(),
                declarations: declarations.to_owned(),
                imports: imports.iter().map(|&import| import.to_owned()).collect(),
            })
            .await
    }
}

const SDK: [&str; 1] = ["@macro-inc/sdk"];
const SDK_AND_HANDLEBARS: [&str; 2] = ["@macro-inc/sdk", "handlebars"];

async fn checker() -> (tempfile::TempDir, Checker) {
    let root = tempfile::tempdir().unwrap();
    let environment = super::super::test::environment(root.path()).await;
    let types = root.path().join("types");
    (root, Checker { environment, types })
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn accepts_a_program_that_uses_the_sdk_as_typed() {
    let (_root, checker) = checker().await;
    let source = r#"
export async function main({ macro, trigger }: StepContext) {
  const decision = await macro.ai.decide({ input: trigger, questions: { invoice: 'Is this an invoice?' } });
  return { invoice: (decision.probabilities.invoice ?? 0) > 0.5 };
}
"#;
    let report = checker
        .report(
            &[SourceFile {
                name: "main.ts".into(),
                source: source.into(),
            }],
            CONTEXT,
            &SDK,
        )
        .await
        .unwrap();
    assert_eq!(report.diagnostics, Vec::new());
    assert_eq!(report.fingerprint, code_execution_core::sdk_fingerprint());
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn reports_sdk_misuse_at_its_line_without_host_paths() {
    let (root, checker) = checker().await;
    let source = r#"export async function main({ macro }: StepContext) {
  await macro.ai.classify({ input: 'x' });
  const count: number = 'many';
  return count;
}
"#;
    let diagnostics = checker.check(source, CONTEXT, &SDK).await.unwrap();
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert!(
        diagnostics[0]
            .message
            .contains("Property 'classify' does not exist")
    );
    assert!(diagnostics[0].message.contains("at main.ts:2:"));
    assert!(diagnostics[1].message.contains("TS2322"));
    let host = root.path().to_string_lossy();
    assert!(
        diagnostics
            .iter()
            .all(|d| !d.message.contains(host.as_ref()))
    );
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn untyped_main_is_an_error() {
    let (_root, checker) = checker().await;
    let source = "export async function main({ macro }) { return macro.users; }\n";
    let diagnostics = checker.check(source, CONTEXT, &SDK).await.unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|d| d.message.contains("implicitly has an 'any' type")),
        "{diagnostics:?}"
    );
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn cannot_read_files_outside_the_check() {
    let (_root, checker) = checker().await;
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.ts");
    tokio::fs::write(&secret, "fixture secret that is not typescript @@@")
        .await
        .unwrap();
    for import in [
        format!("import '{}';", secret.display()),
        format!("import 'file://{}';", secret.display()),
        format!("/// <reference path=\"{}\" />", secret.display()),
        format!("import '../../../../../../../..{}';", secret.display()),
    ] {
        let source = format!(
            "{import}\nexport async function main({{ macro }}: StepContext) {{ return 1; }}\n"
        );
        let diagnostics = checker.check(&source, CONTEXT, &SDK).await.unwrap();
        assert!(!diagnostics.is_empty(), "{import}");
        assert!(
            diagnostics
                .iter()
                .all(|d| !d.message.contains("fixture secret")),
            "{import}: {diagnostics:?}"
        );
    }
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn rejects_empty_and_oversized_source() {
    let (_root, checker) = checker().await;
    assert!(matches!(
        checker.check("  ", CONTEXT, &SDK).await,
        Err(CheckError::InvalidSource)
    ));
    assert!(matches!(
        checker
            .check(&"x".repeat(MAX_SOURCE_BYTES + 1), CONTEXT, &SDK)
            .await,
        Err(CheckError::InvalidSource)
    ));
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn modules_checked_together_see_each_others_types_and_report_by_file() {
    let (_root, checker) = checker().await;
    let declarations = format!("{CONTEXT}\ndeclare global {{ type StepOutput<T> = T; }}\n");
    let first = SourceFile {
        name: "step_0.ts".into(),
        source: "export async function main() { return { count: 3 }; }\n".into(),
    };
    let second = |field: &str| SourceFile {
        name: "step_1.ts".into(),
        source: format!(
            "export async function main(steps: Steps) {{ return steps.read.{field} + 1; }}\ntype Steps = {{ read: StepOutput<Awaited<ReturnType<typeof import('./step_0.ts')['main']>>> }};\n"
        ),
    };
    assert_eq!(
        checker
            .check_files(&[first.clone(), second("count")], &declarations, &SDK,)
            .await
            .unwrap(),
        Vec::new()
    );
    let diagnostics = checker
        .check_files(&[first, second("total")], &declarations, &SDK)
        .await
        .unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].file.as_deref(), Some("step_1.ts"));
    assert!(
        diagnostics[0]
            .message
            .contains("Property 'total' does not exist")
    );
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn file_names_are_plain_typescript_modules() {
    let (_root, checker) = checker().await;
    for name in ["../escape.ts", "main.js", "Main.ts", ".ts"] {
        let file = SourceFile {
            name: name.into(),
            source: "export const x = 1;".into(),
        };
        assert!(matches!(
            checker.check_files(&[file], CONTEXT, &SDK).await,
            Err(CheckError::InvalidSource)
        ));
    }
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn handlebars_is_typed_only_where_programs_can_import_it() {
    let (_root, checker) = checker().await;
    let source = r#"import Handlebars from 'handlebars';
export async function main({ macro }: StepContext) {
  return Handlebars.compile('Hi {{name}}', { strict: true, noEscape: true })({ name: 'Alex' });
}
"#;
    assert_eq!(
        checker
            .check(source, CONTEXT, &SDK_AND_HANDLEBARS)
            .await
            .unwrap(),
        Vec::new()
    );
    let misuse = source.replace("Handlebars.compile", "Handlebars.compiled");
    let diagnostics = checker
        .check(&misuse, CONTEXT, &SDK_AND_HANDLEBARS)
        .await
        .unwrap();
    assert!(
        diagnostics[0]
            .message
            .contains("Property 'compiled' does not exist"),
        "{diagnostics:?}"
    );
    let diagnostics = checker.check(source, CONTEXT, &SDK).await.unwrap();
    assert!(!diagnostics.is_empty());
}

/// An import a check doesn't know is refused, never resolved somewhere.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn an_unknown_import_is_refused() {
    let (_root, checker) = checker().await;
    let source = "export async function main({ macro }: StepContext) { return 1; }\n";
    assert!(matches!(
        checker.check(source, CONTEXT, &["node:fs"]).await,
        Err(CheckError::InvalidSource)
    ));
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn reports_problems_in_the_declarations() {
    let (_root, checker) = checker().await;
    let declarations = format!("{CONTEXT}\ndeclare global {{ type Broken = MissingName; }}\n");
    let source = "export async function main({ macro }: StepContext) { return 1; }\n";
    let diagnostics = checker.check(source, &declarations, &SDK).await.unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0]
            .message
            .contains("Cannot find name 'MissingName'")
    );
}

/// Checks skip declaration files, so this is where the SDK's are checked
/// under the pinned Deno.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_sdk_declarations_type_check() {
    let (root, checker) = checker().await;
    let output = tokio::process::Command::new(super::super::test::deno_binary().await)
        .env_clear()
        .env("DENO_DIR", root.path().join("cache"))
        .env("HOME", root.path())
        .env("NO_COLOR", "1")
        .current_dir(&checker.types)
        .args([
            "check",
            "--quiet",
            "--no-config",
            "--no-lock",
            "--no-remote",
            "--no-npm",
            "--unstable-sloppy-imports",
        ])
        .arg("src/macro.d.ts")
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
