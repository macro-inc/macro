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

/// The declarations for a run of `shape`, with a module or not: `session`,
/// `execution` and `module` are declared exactly when the bootstrap passes
/// them to `main`.
pub(crate) fn program_context(shape: ContextShape, module: bool) -> String {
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
