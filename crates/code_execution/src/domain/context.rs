//! What an attended program's `main` receives, as the ambient declarations it
//! is type-checked with. The SDK's own declarations come from the checker.

use super::ContextShape;

/// `CodeContext` with what every attended run gets.
const BASE: &str = r#"import type { CodeExecution, Macro, MacroOpts } from '@macro-inc/sdk';

declare global {
  /** What an ExecuteCode program's `main` receives. */
  interface CodeContext {
    /** Macro's SDK, authenticated as the acting account. */
    macro: Macro;
    /** A short-lived credential for `new Macro({ token, hosts, webAppUrl })`. Never print, return or persist it. */
    token: string;
    /** The SDK's service hosts for this deployment. */
    hosts: NonNullable<MacroOpts['hosts']>;
    /** The web app origin `webUrl()` links start with. */
    webAppUrl: string;
  }
"#;

/// Added when the run belongs to an agent session.
const SESSION: &str = r#"
  interface CodeContext {
    /** The agent session this program runs in. */
    session: ReturnType<Macro['agentSessions']['byId']>;
    /** The session's id. */
    sessionId: string;
  }
"#;

/// Added when the run is one of a session's code executions.
const EXECUTION: &str = r#"
  interface CodeContext {
    /** This execution, for its reviews and views. */
    execution: CodeExecution;
    /** The execution's id. */
    executionId: string;
  }
"#;

/// Added when the run has a module. Its functions are typed loosely: the
/// module isn't type-checked (its `npm:` imports would need their packages'
/// types), so their parameters and results aren't known here. Only plain
/// data crosses, which the runner checks both ways.
const MODULE: &str = r#"
  /** One of the module's exported functions, called in its worker. */
  type ModuleFunction = (...args: unknown[]) => Promise<any>;
  interface CodeContext {
    /**
     * The module sent with this program: each exported function, called as
     * `module.<name>(...args)`. Arguments and results are copied as plain
     * data (strings, numbers, booleans, null, arrays and plain objects);
     * SDK objects, functions and class instances are refused.
     */
    module: { readonly [name: string]: ModuleFunction };
  }
"#;

/// Programs often import `CodeContext` from the SDK as they would any other
/// type; it is ambient, so let that import name the same type. Drop this if
/// the SDK ever exports a `CodeContext` of its own: the two would clash.
const IMPORTABLE: &str = r#"
declare module '@macro-inc/sdk' {
  /** The ambient `CodeContext`; importing it is optional. */
  export type CodeContext = globalThis.CodeContext;
}
"#;

/// `CodeContext` for a program in Macro's SDK language: only `macro`, and
/// `session`, `execution` and `module` below when the run has them.
const SDK_BASE: &str = r#"import type { CodeExecution, Macro } from '@macro-inc/sdk';

declare global {
  /** What an SDK-language program's `main` receives. */
  interface CodeContext {
    /** Macro's SDK, authenticated as the acting account. */
    macro: Macro;
  }
"#;

/// [`SESSION`] for the SDK language: the session handle, not its id.
const SDK_SESSION: &str = r#"
  interface CodeContext {
    /** The agent session this program runs in. */
    session: ReturnType<Macro['agentSessions']['byId']>;
  }
"#;

/// [`EXECUTION`] for the SDK language: the execution handle, not its id.
const SDK_EXECUTION: &str = r#"
  interface CodeContext {
    /** This execution, for its reviews and views. */
    execution: CodeExecution;
  }
"#;

/// Every name the SDK kind table says a program may use as a type (SDK
/// classes, `Macro`, the shapes that aren't plain data), declared ambient:
/// the SDK language imports nothing, so `item: Task` must resolve without
/// an import. Each alias is `@ts-ignore`d: a listed name the SDK's root
/// doesn't export reads as `any` instead of failing every program's check.
static SDK_TYPES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let names = sdk_catalog::embedded()
        .map(|table| table.data().types.keys().cloned().collect::<Vec<_>>())
        .inspect_err(|error| {
            tracing::error!(error = %error, "the SDK kind table didn't load; SDK types aren't declared");
        })
        .unwrap_or_default();
    names
        .iter()
        .map(|name| format!("  // @ts-ignore\n  type {name} = import('@macro-inc/sdk').{name};\n"))
        .collect()
});

/// The declarations for a run of `shape`, with a module or not: `session`,
/// `execution` and `module` are declared exactly when the bootstrap passes
/// them to `main`.
pub(crate) fn program_context(shape: ContextShape, module: bool) -> String {
    if shape.sdk_language {
        return sdk_program_context(shape, module);
    }
    let mut declarations = BASE.to_owned();
    if shape.session {
        declarations.push_str(SESSION);
    }
    if shape.execution {
        declarations.push_str(EXECUTION);
    }
    if module {
        declarations.push_str(MODULE);
    }
    declarations.push_str("}\n");
    declarations.push_str(IMPORTABLE);
    declarations
}

/// [`program_context`] for a program in Macro's SDK language. Its module's
/// functions are typed loosely, as for any program with a module.
fn sdk_program_context(shape: ContextShape, module: bool) -> String {
    let mut declarations = SDK_BASE.to_owned();
    if shape.session {
        declarations.push_str(SDK_SESSION);
    }
    if shape.execution {
        declarations.push_str(SDK_EXECUTION);
    }
    if module {
        declarations.push_str(MODULE);
    }
    declarations.push_str(&SDK_TYPES);
    declarations.push_str("}\n");
    declarations.push_str(IMPORTABLE);
    declarations
}

#[cfg(test)]
mod test;
