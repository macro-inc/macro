//! The Postgres `teammate_work_log_kind` enum, mirroring the domain's
//! [`teammate_work_log_core::models::WorkLogKind`] so the core carries no
//! SQLx derive. Queries name it `WorkLogKind`, so it keeps that name.

use teammate_work_log_core::models::WorkLogKind as DomainWorkLogKind;

/// What kind of row it is, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "teammate_work_log_kind", rename_all = "snake_case")]
pub(crate) enum WorkLogKind {
    /// What the teammate says it did.
    Note,
    /// A person took over the teammate's computer.
    TakeOver,
    /// The person handed the computer back.
    HandBack,
    /// The teammate met a CAPTCHA.
    Captcha,
    /// The teammate signed in to a site with a vault credential.
    SignIn,
    /// The teammate changed its own layer.
    SelfChange,
    /// Someone asked to revert one of the teammate's self changes.
    RevertRequested,
    /// A landing's tests.
    Tests,
}

impl From<WorkLogKind> for DomainWorkLogKind {
    fn from(kind: WorkLogKind) -> Self {
        match kind {
            WorkLogKind::Note => Self::Note,
            WorkLogKind::TakeOver => Self::TakeOver,
            WorkLogKind::HandBack => Self::HandBack,
            WorkLogKind::Captcha => Self::Captcha,
            WorkLogKind::SignIn => Self::SignIn,
            WorkLogKind::SelfChange => Self::SelfChange,
            WorkLogKind::RevertRequested => Self::RevertRequested,
            WorkLogKind::Tests => Self::Tests,
        }
    }
}

impl From<DomainWorkLogKind> for WorkLogKind {
    fn from(kind: DomainWorkLogKind) -> Self {
        match kind {
            DomainWorkLogKind::Note => Self::Note,
            DomainWorkLogKind::TakeOver => Self::TakeOver,
            DomainWorkLogKind::HandBack => Self::HandBack,
            DomainWorkLogKind::Captcha => Self::Captcha,
            DomainWorkLogKind::SignIn => Self::SignIn,
            DomainWorkLogKind::SelfChange => Self::SelfChange,
            DomainWorkLogKind::RevertRequested => Self::RevertRequested,
            DomainWorkLogKind::Tests => Self::Tests,
        }
    }
}
