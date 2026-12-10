//! G5: exactly one export, `export async function main`, whose parameter is
//! `{ … }: CodeContext` with shorthand names from `macro`, `session`,
//! `execution`, `module`, each at most once.

use crate::ast::{
    BindingProperty, BindingTarget, FunctionDeclaration, Module, ModuleItem, TypeKind,
};
use crate::diagnostic::{Diagnostic, ErrorCode, Span};

/// The names main's parameter may hold.
pub(crate) const CONTEXT_NAMES: &[&str] = &["macro", "session", "execution", "module"];

/// What main receives, for messages.
const WHY_CONTEXT: &str = "main receives only `macro`, `session`, `execution` and `module`; the SDK is already authenticated";

/// The canonical header.
const MAIN_HEADER: &str = "export async function main({ macro }: CodeContext) { … }";

/// An E-CONTEXT diagnostic.
fn context_error(span: Span, found: String, why: &str, write: String) -> Diagnostic {
    Diagnostic::new(ErrorCode::Context, span, found, why, Some(write))
}

/// Checks G5.
pub(crate) fn check_main(module: &Module) -> Result<(), Diagnostic> {
    let mut exports = module.items.iter().filter_map(|item| match item {
        ModuleItem::Export { function, .. } => Some(function),
        _ => None,
    });

    let Some(main) = exports.next() else {
        let span = Span {
            start: 0,
            end: 0,
            line: 1,
            col: 1,
        };
        return Err(context_error(
            span,
            "no `export async function main`".to_string(),
            "the host imports `main` and calls it with what the program needs",
            MAIN_HEADER.to_string(),
        ));
    };
    if let Some(second) = exports.next() {
        return Err(context_error(
            second.name.span,
            format!("a second exported function `{}`", second.name.name),
            "the host imports exactly one function, `main`",
            "declare helpers without `export`".to_string(),
        ));
    }
    if main.name.name != "main" {
        return Err(context_error(
            main.name.span,
            format!("`export async function {}`", main.name.name),
            "the host imports and calls `main`",
            "export async function main({ macro }: CodeContext) { … }, and declare other functions without `export`".to_string(),
        ));
    }
    check_parameter(main)
}

/// Checks main's parameter.
fn check_parameter(main: &FunctionDeclaration) -> Result<(), Diagnostic> {
    let mut params = main.params.iter();
    let Some(param) = params.next() else {
        return Err(context_error(
            main.name.span,
            "main without its parameter".to_string(),
            WHY_CONTEXT,
            "export async function main({ macro }: CodeContext)".to_string(),
        ));
    };
    if let Some(extra) = params.next() {
        return Err(context_error(
            extra.span,
            "a second parameter of main".to_string(),
            WHY_CONTEXT,
            "export async function main({ macro }: CodeContext)".to_string(),
        ));
    }

    let BindingTarget::Object(pattern) = &param.target else {
        return Err(context_error(
            param.span,
            "main's parameter is not `{ … }`".to_string(),
            "main's parameter names exactly what it uses, so nothing else of the context (such as the token) can be reached",
            "export async function main({ macro }: CodeContext)".to_string(),
        ));
    };

    let mut seen: Vec<&str> = Vec::new();
    for property in &pattern.properties {
        let BindingProperty::Single { name, init, span } = property else {
            let span = match property {
                BindingProperty::Single { span, .. } | BindingProperty::Property { span, .. } => {
                    *span
                }
            };
            return Err(context_error(
                span,
                "a renamed property in main's parameter".to_string(),
                WHY_CONTEXT,
                "use the names as they are: export async function main({ macro }: CodeContext)"
                    .to_string(),
            ));
        };
        if !CONTEXT_NAMES.contains(&name.name.as_str()) {
            let kept: Vec<&str> = pattern
                .properties
                .iter()
                .filter_map(|p| match p {
                    BindingProperty::Single { name, .. }
                        if CONTEXT_NAMES.contains(&name.name.as_str()) =>
                    {
                        Some(name.name.as_str())
                    }
                    _ => None,
                })
                .collect();
            let names = if kept.is_empty() {
                "macro".to_string()
            } else {
                kept.join(", ")
            };
            return Err(context_error(
                name.span,
                format!("`{}` in main's parameter", name.name),
                WHY_CONTEXT,
                format!("export async function main({{ {names} }}: CodeContext)"),
            ));
        }
        if init.is_some() {
            return Err(context_error(
                *span,
                format!("a default value for `{}` in main's parameter", name.name),
                WHY_CONTEXT,
                "export async function main({ macro }: CodeContext)".to_string(),
            ));
        }
        if seen.contains(&name.name.as_str()) {
            return Err(Diagnostic::new(
                ErrorCode::Redeclare,
                name.span,
                format!("`{}` twice in main's parameter", name.name),
                "a name is declared once in a scope",
                Some("name it once".to_string()),
            ));
        }
        seen.push(&name.name);
    }
    if let Some(rest) = &pattern.rest {
        return Err(context_error(
            rest.span,
            format!("`...{}` in main's parameter", rest.name),
            WHY_CONTEXT,
            "export async function main({ macro }: CodeContext)".to_string(),
        ));
    }

    let typed = param.type_annotation.as_ref().is_some_and(|ty| {
        matches!(&ty.kind, TypeKind::Reference { name, arguments } if name.name == "CodeContext" && arguments.is_empty())
    });
    if !typed || param.optional || param.init.is_some() {
        return Err(context_error(
            param.span,
            "main's parameter without `: CodeContext`".to_string(),
            "main's parameter is typed `CodeContext`, as the host declares it",
            "export async function main({ macro }: CodeContext)".to_string(),
        ));
    }
    Ok(())
}
