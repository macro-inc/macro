use filter_ast::Expr;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    presence::{literal_anywhere, literal_outside_not},
    share_source::ShareSource,
};

/// A Macro form filter literal. Forms are off by default: only a positive
/// literal outside a `NOT` opts a query into them.
///
/// Trashed forms, and forms kept out of Drive (such as channel polls), are
/// left out unless the filter names [`FormLiteral::Trashed`] or
/// [`FormLiteral::HiddenInDrive`]: a filter that names one decides that
/// state itself.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub enum FormLiteral {
    /// Opt into every form the viewer can open.
    #[serde(rename = "inc")]
    Include,
    /// This form.
    #[serde(rename = "id")]
    Id(Uuid),
    /// Forms owned by this principal.
    #[serde(rename = "o")]
    Owner(Owner),
    /// Forms filed in this folder.
    #[serde(rename = "pid")]
    ProjectId(Uuid),
    /// Forms in the trash (`true`) or out of it (`false`).
    #[serde(rename = "tr")]
    Trashed(bool),
    /// Forms kept out of Drive (`true`) or not (`false`).
    #[serde(rename = "hid")]
    HiddenInDrive(bool),
    /// Forms the viewer holds a grant on through this kind of source.
    #[serde(rename = "ss")]
    ShareSource(ShareSource),
}

/// Whether the expression asks for forms at all: a positive literal outside
/// a `NOT`. A missing filter or a solely negative one keeps them out.
pub fn forms_requested(filter: Option<&Expr<FormLiteral>>) -> bool {
    literal_outside_not(filter, |_| true)
}

/// Whether the filter decides trash state itself; otherwise trashed forms
/// are left out.
pub fn form_filter_names_trash(filter: Option<&Expr<FormLiteral>>) -> bool {
    literal_anywhere(filter, |literal| matches!(literal, FormLiteral::Trashed(_)))
}

/// Whether the filter decides Drive visibility itself; otherwise forms kept
/// out of Drive are left out.
pub fn form_filter_names_hidden(filter: Option<&Expr<FormLiteral>>) -> bool {
    literal_anywhere(filter, |literal| {
        matches!(literal, FormLiteral::HiddenInDrive(_))
    })
}
