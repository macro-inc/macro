//! A CRM import's logged activities, kept as CRM notes: markdown documents
//! shared with the team (never by link), filed under companies and contacts
//! through their Companies and Contacts properties.

use documents::domain::ports::TaskPropertiesPort as _;
use import::domain::ports::{
    ImportVisibility, NewCrmNote, SharedEntity, SourceDates, WorkspaceWriter as _,
};
use macro_user_id::user_id::MacroUserIdStr;
use model::document::MAX_DOCUMENT_NAME_GRAPHEMES;
use models_properties::{EntityReference, EntityType, api::SetPropertyValue};
use system_properties::SystemPropertyKey;
use unicode_segmentation::UnicodeSegmentation as _;
use uuid::Uuid;

use crate::{ToolEntityCreator, tool_context::ImportedContent};

impl ToolEntityCreator {
    /// Create note `id` and file it under `note`'s companies and contacts.
    /// Returns whether this call made the document. Safe to repeat: a
    /// document `id` that exists already (an interrupted earlier attempt)
    /// keeps its content, and is shared and filed again, so a create that
    /// stopped before its links were set is finished.
    // No `err`: a document or property error can quote the note's name,
    // which is an email's subject. The import's span records the failure's
    // kind.
    #[tracing::instrument(
        name = "import.crm.create_note",
        skip_all,
        fields(note_id = %id, companies = note.companies.len(), contacts = note.contacts.len(), created = tracing::field::Empty)
    )]
    pub(crate) async fn create_crm_note(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        note: &NewCrmNote,
    ) -> anyhow::Result<bool> {
        let name: String = note
            .name
            .trim()
            .graphemes(true)
            .take(MAX_DOCUMENT_NAME_GRAPHEMES)
            .collect();
        // Created when the activity happened. Sharing and filing it below
        // still move its last-edited time to now, as for other imports.
        let dates = note.occurred.map(|occurred| SourceDates {
            created: occurred,
            last_edited: occurred,
        });
        let created = self
            .create_doc(
                user,
                Some(id),
                &name,
                ImportedContent::Markdown(note.markdown.clone()),
                documents::domain::create::MarkdownSubtype::Note,
                None,
                dates,
                // What was logged on a customer is never behind a link, even
                // where the team's documents default to one.
                ImportVisibility::Personal,
            )
            .await
            .map(|created| created.document_id().to_owned());
        let made = created.is_ok();
        tracing::Span::current().record("created", made);
        let document = crate::import_workspace::already_created(created, id)?;

        // CRM records belong to the team, and so does what was logged on
        // them. Shared before anything else, so a teammate who takes the
        // write over can finish the note.
        self.share_with_team(user, SharedEntity::Document(id))
            .await?;

        // The links are what makes the document a CRM note, so a failure to
        // set them fails the note; the next attempt sets them again.
        let principal = Self::creation_principal(user);
        for (key, kind, records) in [
            (
                SystemPropertyKey::Companies,
                EntityType::Company,
                &note.companies,
            ),
            (
                SystemPropertyKey::Contacts,
                EntityType::Contact,
                &note.contacts,
            ),
        ] {
            // A new note with nothing to file it under has nothing to set;
            // one found again is cleared of what an earlier attempt set.
            let value = match (records.is_empty(), made) {
                (true, true) => continue,
                (true, false) => None,
                (false, _) => Some(SetPropertyValue::MultiEntityReference {
                    references: records
                        .iter()
                        .map(|record| EntityReference::new(record.to_string(), kind))
                        .collect(),
                }),
            };
            self.task_properties
                .set_entity_property(&principal, &document, key.uuid(), value)
                .await?;
        }
        Ok(made)
    }
}
