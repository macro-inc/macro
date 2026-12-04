use filter_ast::Expr;
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    presence::{literal_anywhere, literal_outside_not},
    share_source::ShareSource,
};

/// A Macro database filter literal. Databases are off by default: only a
/// positive literal outside a `NOT` opts a query into them.
///
/// Trashed databases, and databases behind a form kept out of Drive (such
/// as a channel poll's), are left out unless the filter names
/// [`DatabaseLiteral::Trashed`] or [`DatabaseLiteral::HiddenInDrive`]: a
/// filter that names one decides that state itself.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub enum DatabaseLiteral {
    /// Opt into every database the viewer can open.
    #[serde(rename = "inc")]
    Include,
    /// This database.
    #[serde(rename = "id")]
    Id(Uuid),
    /// Databases owned by this principal.
    #[serde(rename = "o")]
    Owner(Owner),
    /// Databases filed in this folder.
    #[serde(rename = "pid")]
    ProjectId(Uuid),
    /// Databases in the trash (`true`) or out of it (`false`).
    #[serde(rename = "tr")]
    Trashed(bool),
    /// Databases behind a form kept out of Drive (`true`) or not (`false`).
    #[serde(rename = "hid")]
    HiddenInDrive(bool),
    /// Databases the viewer holds a grant on through this kind of source.
    /// A database reached only through a form over it matches neither.
    #[serde(rename = "ss")]
    ShareSource(ShareSource),
}

/// Whether the expression asks for databases at all: a positive literal
/// outside a `NOT`. A missing filter or a solely negative one keeps them out.
pub fn databases_requested(filter: Option<&Expr<DatabaseLiteral>>) -> bool {
    literal_outside_not(filter, |_| true)
}

/// Whether the filter decides trash state itself; otherwise trashed
/// databases are left out.
pub fn database_filter_names_trash(filter: Option<&Expr<DatabaseLiteral>>) -> bool {
    literal_anywhere(filter, |literal| {
        matches!(literal, DatabaseLiteral::Trashed(_))
    })
}

/// Whether the filter decides Drive visibility itself; otherwise databases
/// behind a form kept out of Drive are left out.
pub fn database_filter_names_hidden(filter: Option<&Expr<DatabaseLiteral>>) -> bool {
    literal_anywhere(filter, |literal| {
        matches!(literal, DatabaseLiteral::HiddenInDrive(_))
    })
}
