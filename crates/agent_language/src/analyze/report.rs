//! The report (section 3.4) and the one place that decides which key(s) a
//! resolved member reports.

use std::collections::BTreeSet;

use super::{Analysis, CallSite};
use crate::diagnostic::Span;
use crate::table::Hint;

/// Whether a reported key needs permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SiteKind {
    /// A request-making member: a policy decides it.
    Request,
    /// A member that makes no request: listed so a reviewer can see how kinds
    /// were established.
    Free,
}

/// What the table says about a member that was resolved on a receiver.
pub(super) struct Resolved<'t> {
    /// The receiver the member was resolved on (`Task`).
    pub receiver: &'t str,
    /// The member name (`rename`).
    pub member: &'t str,
    /// Whether calling or reading it makes a request.
    pub request: bool,
    /// The table's hint class.
    pub hint: Option<Hint>,
    /// The class that declares it (`Document`).
    pub declared_in: Option<&'t str>,
}

/// One key a resolved member reports.
pub(super) struct ReportedKey {
    pub key: String,
    pub kind: SiteKind,
}

/// The key(s) a member resolved on a receiver reports (D22): `C.m`, keyed by
/// the receiver it is called on, never only by the declaring class.
///
/// This is the single policy decision of the report. Open question Q4 (a
/// handle is a view) may widen it, for example to also report the key of
/// every receiver that inherits `declared_in`'s member; that change belongs
/// here and nowhere else.
pub(super) fn reported_keys(resolved: &Resolved<'_>) -> Vec<ReportedKey> {
    let kind = if resolved.request {
        SiteKind::Request
    } else {
        SiteKind::Free
    };

    vec![ReportedKey {
        key: format!("{}.{}", resolved.receiver, resolved.member),
        kind,
    }]
}

/// The keys collected so far.
#[derive(Default)]
pub(super) struct Report {
    methods: BTreeSet<String>,
    free: BTreeSet<String>,
    module_functions: BTreeSet<String>,
    sites: BTreeSet<CallSite>,
}

impl Report {
    /// Records the keys a resolved member reports, at the member name's span,
    /// and returns them (messages name exactly what the report holds).
    pub fn member(&mut self, resolved: &Resolved<'_>, at: Span) -> Vec<String> {
        let mut keys = Vec::new();
        for reported in reported_keys(resolved) {
            keys.push(reported.key.clone());
            match reported.kind {
                SiteKind::Request => self.methods.insert(reported.key.clone()),
                SiteKind::Free => self.free.insert(reported.key.clone()),
            };

            self.sites.insert(CallSite {
                line: at.line,
                col: at.col,
                key: reported.key,
                kind: reported.kind,
                hint: resolved.hint.filter(|_| resolved.request),
                receiver: resolved.receiver.to_string(),
                member: resolved.member.to_string(),
                declared_in: resolved.declared_in.map(str::to_string),
            });
        }
        keys
    }

    /// Records a module function call (K-MODULE).
    pub fn module_function(&mut self, name: &str) {
        self.module_functions.insert(name.to_string());
    }

    pub fn into_analysis(self) -> Analysis {
        Analysis {
            methods: self.methods,
            module_functions: self.module_functions,
            free: self.free,
            calls: self.sites.into_iter().collect(),
        }
    }
}
