use super::*;

#[derive(Clone)]
struct Kinds(Option<DocumentClass>);

#[derive(Debug, thiserror::Error)]
#[error("lookup failed")]
struct LookupFailed;

impl DocumentKinds for Kinds {
    type Err = LookupFailed;

    async fn class_of(&self, _document_id: &str) -> Result<Option<DocumentClass>, LookupFailed> {
        Ok(self.0)
    }
}

async fn check(real: Option<DocumentClass>, handle: &str) -> Result<(), HandleMismatch> {
    check_handle(&Kinds(real), HandleTypePolicy::RefuseMismatch, handle, "d")
        .await
        .unwrap()
}

#[test]
fn a_documents_class_is_its_task_mark_then_its_file_type() {
    assert_eq!(DocumentClass::of(Some("md"), true), DocumentClass::Task);
    assert_eq!(
        DocumentClass::of(Some("spreadsheet"), false),
        DocumentClass::Spreadsheet
    );
    assert_eq!(
        DocumentClass::of(Some("md"), false),
        DocumentClass::Document
    );
    assert_eq!(DocumentClass::of(None, false), DocumentClass::Document);
}

/// A `Document` handle on a task can't sidestep the task's permissions, nor
/// a `Spreadsheet` handle on one; a matched handle passes.
#[tokio::test]
async fn a_mismatched_handle_is_refused_and_a_matched_one_passes() {
    use DocumentClass::*;
    assert_eq!(
        check(Some(Task), "Document").await,
        Err(HandleMismatch {
            handle: Document,
            real: Task
        })
    );
    assert!(check(Some(Task), "Spreadsheet").await.is_err());
    assert!(check(Some(Document), "Task").await.is_err());
    assert!(check(Some(Spreadsheet), "Document").await.is_err());
    for class in [Document, Task, Spreadsheet] {
        assert_eq!(check(Some(class), &class.to_string()).await, Ok(()));
    }
}

/// Classes outside the document family, unknown documents, and the
/// `Allow` switch pass.
#[tokio::test]
async fn other_classes_unknown_documents_and_allow_pass() {
    assert_eq!(check(Some(DocumentClass::Task), "Project").await, Ok(()));
    assert_eq!(check(None, "Document").await, Ok(()));
    assert_eq!(
        check_handle(
            &Kinds(Some(DocumentClass::Task)),
            HandleTypePolicy::Allow,
            "Document",
            "d"
        )
        .await
        .unwrap(),
        Ok(())
    );
}

/// The refusal names what the id is and the selector to use.
#[test]
fn the_refusal_names_the_right_selector() {
    let message = HandleMismatch {
        handle: DocumentClass::Document,
        real: DocumentClass::Task,
    }
    .message();
    assert!(
        message.starts_with("This id is a task, not a document"),
        "{message}"
    );
    assert!(message.contains("macro.tasks.byId(id)"), "{message}");
}

/// An `Artifact` handle is a `Document` one: it passes on an artifact (a
/// plain document) and is refused on a task. Other classes are no document
/// handle.
#[tokio::test]
async fn an_artifact_handle_is_a_document_handle() {
    assert_eq!(
        DocumentClass::of_handle("Artifact"),
        Some(DocumentClass::Document)
    );
    assert_eq!(DocumentClass::of_handle("Task"), Some(DocumentClass::Task));
    assert_eq!(DocumentClass::of_handle("Project"), None);
    assert_eq!(
        DocumentClass::of(Some("artifact"), false),
        DocumentClass::Document
    );
    assert_eq!(
        check(Some(DocumentClass::Document), "Artifact").await,
        Ok(())
    );
    assert_eq!(
        check(Some(DocumentClass::Task), "Artifact").await,
        Err(HandleMismatch {
            handle: DocumentClass::Document,
            real: DocumentClass::Task
        })
    );
}
