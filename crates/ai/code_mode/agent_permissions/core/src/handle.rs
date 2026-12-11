//! A handle is a view: `macro.documents.byId(taskId).delete()` is a
//! `Document` handle on a task, and reports `Document.delete`, so a person
//! who denied `Task.delete` would not be protected. For permission-gated
//! runs the policy applies to the entity a handle's id really is: a request
//! made through a document-family handle (`Document`, `Task`, `Spreadsheet`,
//! and `Artifact`, a `Document`) whose class isn't the document's real type
//! is refused, naming the right handle (GRAMMAR.md Q4, "backend refuses the
//! mismatched handle").
//!
//! The switch is [`HANDLE_TYPE_POLICY`].

#[cfg(test)]
mod test;

use std::future::Future;

/// What happens to a gated run's request whose handle class doesn't match
/// its document's real type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleTypePolicy {
    /// Refuse it, naming the handle to use instead.
    RefuseMismatch,
    /// Let it through: policies then apply to the class the handle claims.
    Allow,
}

/// Q4's default, pending a decision: a gated run reaches a document only
/// through a handle of its real type. The other choice is to evaluate a
/// policy on a declared method against every receiver that inherits it.
pub const HANDLE_TYPE_POLICY: HandleTypePolicy = HandleTypePolicy::RefuseMismatch;

/// The SDK handle classes of documents, each a real document type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString, strum::Display)]
pub enum DocumentClass {
    /// Any document that is neither a task nor a spreadsheet.
    Document,
    /// A task document.
    Task,
    /// A native spreadsheet.
    Spreadsheet,
}

impl DocumentClass {
    /// The class of a stored document: its file type and whether it is a
    /// task.
    pub fn of(file_type: Option<&str>, task: bool) -> Self {
        match (task, file_type) {
            (true, _) => Self::Task,
            (false, Some("spreadsheet")) => Self::Spreadsheet,
            _ => Self::Document,
        }
    }

    /// The document class an SDK handle class stands for: the family's own
    /// classes, and `Artifact`, a `Document` subclass whose document methods
    /// act on any document. `None` for a class outside the family.
    pub fn of_handle(class: &str) -> Option<Self> {
        match class {
            "Artifact" => Some(Self::Document),
            class => class.parse().ok(),
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Task => "task",
            Self::Spreadsheet => "spreadsheet",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Document => "macro.documents.byId(id)",
            Self::Task => "macro.tasks.byId(id)",
            Self::Spreadsheet => "macro.documents.spreadsheet(macro.documents.byId(id))",
        }
    }
}

/// A handle whose class isn't its document's real type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleMismatch {
    /// The class the program's handle has.
    pub handle: DocumentClass,
    /// What the document really is.
    pub real: DocumentClass,
}

impl HandleMismatch {
    /// The refusal the agent reads, saying which handle to use.
    pub fn message(&self) -> String {
        format!(
            "This id is a {real}, not a {handle}: reach it through {selector}, so the permissions for {class} methods apply to it. A {handle_class} handle can't be used on a {real}.",
            real = self.real.noun(),
            handle = self.handle.noun(),
            selector = self.real.selector(),
            class = self.real,
            handle_class = self.handle,
        )
    }
}

/// Reads what a document really is.
pub trait DocumentKinds: Clone + Send + Sync + 'static {
    /// Why a lookup failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The real class of `document_id`, or `None` when there is no such
    /// document (the route then answers for itself).
    fn class_of(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<DocumentClass>, Self::Err>> + Send;
}

/// Check a gated run's request on `document_id` made through a handle of
/// class `handle` (the SDK class name the request named). A class outside
/// the document family, an unknown document, or [`HandleTypePolicy::Allow`]
/// passes without a lookup where it can.
pub async fn check_handle<K: DocumentKinds>(
    kinds: &K,
    policy: HandleTypePolicy,
    handle: &str,
    document_id: &str,
) -> Result<Result<(), HandleMismatch>, K::Err> {
    if policy == HandleTypePolicy::Allow {
        return Ok(Ok(()));
    }
    let Some(handle) = DocumentClass::of_handle(handle) else {
        return Ok(Ok(()));
    };
    Ok(match kinds.class_of(document_id).await? {
        Some(real) if real != handle => Err(HandleMismatch { handle, real }),
        _ => Ok(()),
    })
}
