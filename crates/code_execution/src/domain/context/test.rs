use super::*;

const SDK_SESSION_PROGRAM: ContextShape = ContextShape {
    session: true,
    execution: true,
    sdk_language: true,
};

#[test]
fn an_sdk_language_program_names_only_its_four_handles_and_every_sdk_type() {
    let declarations = program_context(SDK_SESSION_PROGRAM, true);
    for handle in [
        "macro: Macro;",
        "session:",
        "execution: CodeExecution;",
        "module:",
    ] {
        assert!(declarations.contains(handle), "{handle}");
    }
    for hidden in [
        "token:",
        "hosts:",
        "webAppUrl:",
        "sessionId:",
        "executionId:",
    ] {
        assert!(!declarations.contains(hidden), "{hidden}");
    }
    assert!(
        declarations.contains("  // @ts-ignore\n  type Task = import('@macro-inc/sdk').Task;\n")
    );
    assert!(declarations.contains("  type Macro = import('@macro-inc/sdk').Macro;\n"));
    // A program without a module is told of none.
    assert!(!program_context(SDK_SESSION_PROGRAM, false).contains("module:"));
}

#[test]
fn a_typescript_program_is_checked_as_before() {
    let shape = ContextShape {
        session: true,
        execution: true,
        sdk_language: false,
    };
    let declarations = program_context(shape, false);
    assert!(declarations.contains("token: string;"));
    assert!(!declarations.contains("import('@macro-inc/sdk').Task"));
}
