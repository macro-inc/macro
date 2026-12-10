//! The analyzer of section 3: one pass over the tree in text order that gives
//! every expression a [`Kind`], checks each construct's rule (K-…), and
//! collects the report: every SDK key a call site in the text can reach.
//!
//! The rules live in the submodules, one function or match arm per rule,
//! named in a comment with its rule id. The mapping from a resolved member to
//! the key(s) it reports is the one function [`report::reported_keys`], so a
//! change of policy (open question Q4) is a one-function edit.

mod annot;
mod builtins;
mod call;
mod expect;
mod expr;
mod function;
mod member;
mod messages;
mod method_names;
mod methods;
mod prescan;
mod report;
mod scope;
mod stmt;

use std::collections::{BTreeSet, HashSet};

use crate::ast::Module;
use crate::diagnostic::{Diagnostic, ErrorCode, Span};
use crate::table::{Hint, KindTable, TableView};

pub use report::SiteKind;

/// Every typing rule of section 3.3, by id. Each is named in a comment at
/// the code that applies it, and has tests (`tests/rules.rs`).
pub const RULES: &[&str] = &[
    "K-NAME",
    "K-CTX",
    "K-BIND",
    "K-BIND-T",
    "K-PENDING",
    "K-ASSIGN",
    "K-ASSIGN-M",
    "K-DESTRUCT",
    "K-LIT",
    "K-TEMPLATE",
    "K-ARRAY",
    "K-OBJECT",
    "K-NOFN",
    "K-SDKPROP",
    "K-MEMBER",
    "K-RAW",
    "K-INDEX",
    "K-SDKCALL",
    "K-MODULE",
    "K-CALL",
    "K-BUILTIN",
    "K-DATACALL",
    "K-LISTCALL",
    "K-THEN",
    "K-CALLBACK",
    "K-FN",
    "K-FN-FWD",
    "K-ANNOT",
    "K-AS",
    "K-OP",
    "K-EQ",
    "K-LOGIC",
    "K-AWAIT",
    "K-FLOAT",
    "K-FOR",
    "K-TRY",
    "K-THROW",
    "K-NOSPREAD",
    "K-RESULT",
];

/// Every code the analyzer reports (the parser reports [`ErrorCode::PARSER`]).
pub const ANALYZER_CODES: &[ErrorCode] = &[
    ErrorCode::NotValue,
    ErrorCode::Context,
    ErrorCode::Hidden,
    ErrorCode::Uncalled,
    ErrorCode::NoMember,
    ErrorCode::NotCallable,
    ErrorCode::Index,
    ErrorCode::Key,
    ErrorCode::Raw,
    ErrorCode::Kind,
    ErrorCode::Arg,
    ErrorCode::Mixed,
    ErrorCode::Result,
    ErrorCode::ModuleArg,
    ErrorCode::Fn,
    ErrorCode::Float,
    ErrorCode::SdkArg,
    ErrorCode::Spread,
    ErrorCode::NoDataMethod,
    ErrorCode::Unknown,
    ErrorCode::Callee,
    ErrorCode::ReturnType,
    ErrorCode::AwaitTest,
    ErrorCode::Assign,
    ErrorCode::NotData,
    ErrorCode::Iterate,
];

/// The most diagnostics one analysis reports (section 7).
const MAX_DIAGNOSTICS: usize = 20;

/// The report of an accepted program (section 3.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Every request-making key (K-SDKCALL and K-SDKPROP with `request: true`):
    /// the set a policy is evaluated on.
    pub methods: BTreeSet<String>,
    /// Module functions called (K-MODULE).
    pub module_functions: BTreeSet<String>,
    /// SDK members resolved with `request: false`.
    pub free: BTreeSet<String>,
    /// Every site that reported a key, in text order, one per (position, key).
    pub calls: Vec<CallSite>,
}

/// One place in the text that reported a key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallSite {
    /// Line of the member name, from 1.
    pub line: u32,
    /// Column of the member name in characters, from 1.
    pub col: u32,
    /// The key, `<receiver>.<member>`.
    pub key: String,
    /// Whether the key needs permission or is free.
    pub kind: SiteKind,
    /// The table's hint class for a request-making member.
    pub hint: Option<Hint>,
    /// The receiver the member was resolved on.
    pub receiver: String,
    /// The member name.
    pub member: String,
    /// The class that declares the member, when the receiver inherits it.
    pub declared_in: Option<String>,
}

/// The analysis of a parsed program: its report, and its diagnostics (empty
/// when the program is accepted).
///
/// Keys are collected at the site before any rule there is checked, so the
/// report of a rejected program still holds every key reached up to and past
/// its errors (A49); only an accepted program's report is a permission request.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// The keys collected.
    pub analysis: Analysis,
    /// Up to 20 diagnostics, one per span, in the order found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Outcome {
    /// The analysis when there are no diagnostics, the diagnostics otherwise.
    pub fn into_result(self) -> Result<Analysis, Vec<Diagnostic>> {
        if self.diagnostics.is_empty() {
            Ok(self.analysis)
        } else {
            Err(self.diagnostics)
        }
    }
}

/// Analyzes a parsed program against a kind table.
pub fn analyze_module(module: &Module, src: &str, table: &KindTable) -> Outcome {
    let mut analyzer = Analyzer::new(src, table);
    analyzer.module(module);
    analyzer.finish()
}

/// The analyzer's state during one pass.
pub(crate) struct Analyzer<'a> {
    table: TableView<'a>,
    src: &'a str,
    scopes: scope::Scopes,
    functions: Vec<function::FunctionInfo>,
    frames: Vec<function::Frame>,
    /// `let` names written other than by `++`, `--`, `+= n`, `-= n` (K-BIND's pre-scan).
    non_numeric_writes: HashSet<String>,
    report: report::Report,
    diagnostics: Vec<Diagnostic>,
    reported_spans: HashSet<(usize, usize)>,
    /// The name being declared, for messages (`const target = …`).
    declaring: Option<String>,
    /// The span and key(s) of the last SDK call, for E-FLOAT's message.
    last_sdk_call: Option<(Span, String)>,
    /// Parameters are being bound: they are never pending (K-PENDING is for
    /// declarations), since a caller's array may be what they hold.
    binding_parameters: bool,
    /// Some rule produced no kind. Every such rule reports a diagnostic; if
    /// one ever did not, the program is refused anyway (see `finish`).
    failed: bool,
}

impl<'a> Analyzer<'a> {
    fn new(src: &'a str, table: &'a KindTable) -> Self {
        Analyzer {
            table: TableView::new(table),
            src,
            scopes: scope::Scopes::default(),
            functions: Vec::new(),
            frames: Vec::new(),
            non_numeric_writes: HashSet::new(),
            report: report::Report::default(),
            diagnostics: Vec::new(),
            reported_spans: HashSet::new(),
            declaring: None,
            last_sdk_call: None,
            binding_parameters: false,
            failed: false,
        }
    }

    fn finish(mut self) -> Outcome {
        // A rule that produced no kind without saying why must not let the
        // program through: the checks after it were skipped.
        if self.failed && self.diagnostics.is_empty() {
            self.diagnostics.push(Diagnostic::new(
                ErrorCode::Syntax,
                Span {
                    start: 0,
                    end: self.src.len(),
                    line: 1,
                    col: 1,
                },
                "a program the checker could not analyze",
                "every value must have a kind the checker can verify",
                None,
            ));
        }

        Outcome {
            analysis: self.report.into_analysis(),
            diagnostics: self.diagnostics,
        }
    }

    /// Records a diagnostic: at most 20, one per span.
    fn error(
        &mut self,
        code: ErrorCode,
        span: Span,
        found: impl Into<String>,
        why: impl Into<String>,
        write: Option<String>,
    ) {
        if self.diagnostics.len() >= MAX_DIAGNOSTICS {
            return;
        }

        if !self.reported_spans.insert((span.start, span.end)) {
            return;
        }

        self.diagnostics
            .push(Diagnostic::new(code, span, found, why, write));
    }

    /// The source text of a span, shortened for a message.
    fn text(&self, span: Span) -> String {
        messages::quote(self.src.get(span.start..span.end).unwrap_or(""))
    }
}

#[cfg(test)]
mod test;
