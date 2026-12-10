use super::*;

const CONTEXT: &str = r#"import type { Macro } from '@macro-inc/sdk';
declare global {
  interface StepContext { macro: Macro; trigger: Record<string, unknown> }
}
"#;

async fn checker() -> (tempfile::TempDir, DenoChecker) {
    let root = tempfile::tempdir().unwrap();
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let binary = PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim());
    let checker = DenoChecker::new(binary, root.path().to_owned(), 2, 4, 64 * 1024)
        .await
        .unwrap();
    (root, checker)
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
    assert_eq!(
        checker
            .check(source, CONTEXT, ProgramImports::Sdk)
            .await
            .unwrap(),
        Vec::new()
    );
    assert_eq!(checker.sdk_fingerprint(), sdk_fingerprint());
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
    let diagnostics = checker
        .check(source, CONTEXT, ProgramImports::Sdk)
        .await
        .unwrap();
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
    let diagnostics = checker
        .check(source, CONTEXT, ProgramImports::Sdk)
        .await
        .unwrap();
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
        let diagnostics = checker
            .check(&source, CONTEXT, ProgramImports::Sdk)
            .await
            .unwrap();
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
        checker.check("  ", CONTEXT, ProgramImports::Sdk).await,
        Err(CheckError::InvalidSource)
    ));
    assert!(matches!(
        checker
            .check(&"x".repeat(64 * 1024 + 1), CONTEXT, ProgramImports::Sdk)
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
            .check_files(
                &[first.clone(), second("count")],
                &declarations,
                ProgramImports::Sdk,
            )
            .await
            .unwrap(),
        Vec::new()
    );
    let diagnostics = checker
        .check_files(
            &[first, second("total")],
            &declarations,
            ProgramImports::Sdk,
        )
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
            checker
                .check_files(&[file], CONTEXT, ProgramImports::Sdk)
                .await,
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
            .check(source, CONTEXT, ProgramImports::SdkAndHandlebars)
            .await
            .unwrap(),
        Vec::new()
    );
    let misuse = source.replace("Handlebars.compile", "Handlebars.compiled");
    let diagnostics = checker
        .check(&misuse, CONTEXT, ProgramImports::SdkAndHandlebars)
        .await
        .unwrap();
    assert!(
        diagnostics[0]
            .message
            .contains("Property 'compiled' does not exist"),
        "{diagnostics:?}"
    );
    let diagnostics = checker
        .check(source, CONTEXT, ProgramImports::Sdk)
        .await
        .unwrap();
    assert!(!diagnostics.is_empty());
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_check_past_the_queue_is_busy_at_once() {
    let root = tempfile::tempdir().unwrap();
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    let binary = PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim());
    let checker = DenoChecker::new(binary, root.path().to_owned(), 1, 0, 64 * 1024)
        .await
        .unwrap();
    let source = "export async function main({ macro }: StepContext) { return 1; }\n";
    // The first check holds the only place; the second is polled after it.
    let (first, second) = tokio::join!(
        checker.check(source, CONTEXT, ProgramImports::Sdk),
        checker.check(source, CONTEXT, ProgramImports::Sdk),
    );
    assert_eq!(first.unwrap(), Vec::new());
    assert!(matches!(second, Err(CheckError::Busy)), "{second:?}");
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn reports_problems_in_the_declarations() {
    let (_root, checker) = checker().await;
    let declarations = format!("{CONTEXT}\ndeclare global {{ type Broken = MissingName; }}\n");
    let source = "export async function main({ macro }: StepContext) { return 1; }\n";
    let diagnostics = checker
        .check(source, &declarations, ProgramImports::Sdk)
        .await
        .unwrap();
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
    let output = Command::new(&checker.binary)
        .env_clear()
        .env("DENO_DIR", root.path().join("cache"))
        .env("HOME", root.path())
        .env("NO_COLOR", "1")
        .current_dir(&checker.types)
        .args(["check", "--quiet", "--no-config"])
        .args(OFFLINE)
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

#[test]
fn slot_dir_guard_wipes_files_and_returns_slot_on_drop() {
    let root = tempfile::tempdir().unwrap();
    let slot = root.path().join("slot-0");
    std::fs::create_dir_all(slot.join("nested")).unwrap();
    std::fs::write(slot.join("main.ts"), "export const secret = 1;").unwrap();
    std::fs::write(slot.join("nested/helper.ts"), "export const x = 2;").unwrap();

    let pool = Arc::new(std::sync::Mutex::new(vec![slot.clone()]));
    {
        let leased = pool.lock().unwrap().pop().unwrap();
        let guard = SlotDirGuard {
            path: leased,
            pool: Arc::clone(&pool),
        };
        assert_eq!(guard.path(), slot.as_path());
        assert!(pool.lock().unwrap().is_empty());
    }

    assert_eq!(pool.lock().unwrap().as_slice(), std::slice::from_ref(&slot));
    assert!(
        std::fs::read_dir(&slot).unwrap().next().is_none(),
        "slot directory must be empty after guard drops"
    );
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn warm_cache_and_slot_reuse_leave_zero_cross_run_leakage() {
    let root = tempfile::tempdir().unwrap();
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let binary = PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim());
    // Single slot guarantees every check reuses `slot-0`.
    let checker = DenoChecker::new(binary, root.path().to_owned(), 1, 2, 64 * 1024)
        .await
        .unwrap();

    checker.warm_cache().await;
    let slot = root.path().join("slot-0");
    assert!(
        std::fs::read_dir(&slot).unwrap().next().is_none(),
        "warm_cache must wipe slot-0 on drop"
    );

    // First check writes a helper module alongside main.ts.
    let first_files = [
        SourceFile {
            name: "secret_helper.ts".into(),
            source: "export const SECRET_VALUE = 42;\n".into(),
        },
        SourceFile {
            name: "main.ts".into(),
            source: "import { SECRET_VALUE } from './secret_helper.ts';\nexport async function main({ macro }: StepContext) { return SECRET_VALUE; }\n".into(),
        },
    ];
    assert_eq!(
        checker
            .check_files(&first_files, CONTEXT, ProgramImports::Sdk)
            .await
            .unwrap(),
        Vec::new()
    );
    assert!(
        std::fs::read_dir(&slot).unwrap().next().is_none(),
        "slot-0 must be empty immediately after check completes"
    );

    // Next check on the exact same slot must NOT see `secret_helper.ts`.
    let probe = "import { SECRET_VALUE } from './secret_helper.ts';\nexport async function main({ macro }: StepContext) { return SECRET_VALUE; }\n";
    let diagnostics = checker
        .check(probe, CONTEXT, ProgramImports::Sdk)
        .await
        .unwrap();
    assert!(
        !diagnostics.is_empty(),
        "second check must not see leftover files from previous check in slot-0"
    );
    assert!(
        std::fs::read_dir(&slot).unwrap().next().is_none(),
        "slot-0 must remain empty after failed check"
    );
}
