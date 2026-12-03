//! Logged activities (emails, notes, meetings) as CRM notes: what a plan
//! keeps of one, and the note written from it.

use std::collections::{HashMap, HashSet};

use connectors::McpConnectionsService;
use import_notion::domain::ports::NotionConnections;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::models::{ImportEntity, ImportKind, ImportSource};
use crate::domain::ports::{
    CanonicalImportRepo, EntityCreator, ImportError, ImportRepo, NewCrmNote, NotionPlanRepo,
    NotionRunRepo, Result, SlackWorkspaceSource, WorkspaceWriter, WrittenObjects,
};
use crate::domain::service::ImportServiceImpl;

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    /// The note to write for `activity`, filed under the CRM records its
    /// contacts and companies became. A record the owner left out is named
    /// in the note; one whose write failed or is still a teammate's fails
    /// the activity, so the next plan links it rather than losing the link.
    pub(super) async fn activity_note(
        &self,
        user: &MacroUserIdStr<'static>,
        title: &str,
        activity: &ActivityPlan,
        source: ImportSource,
        targets: &mut HashMap<String, Uuid>,
        left_out: &HashSet<String>,
    ) -> Result<NewCrmNote> {
        let mut unlinked = activity.unresolved.clone();
        let mut linked = [Vec::new(), Vec::new()];
        for (records, linked) in [&activity.contacts, &activity.companies]
            .into_iter()
            .zip(&mut linked)
        {
            for record in records {
                if left_out.contains(record.key.as_str()) {
                    unlinked.push(record.title.clone());
                    continue;
                }
                let target = self
                    .linked_target(user, &record.key, targets)
                    .await?
                    .ok_or(ImportError::NotReady(
                        "A contact or company it is filed under has not been imported. Plan again to retry this activity.",
                    ))?;
                // Two source records merged into one are one link.
                if !linked.contains(&target) {
                    linked.push(target);
                }
            }
        }
        let [contacts, companies] = linked;
        Ok(NewCrmNote {
            name: title.to_owned(),
            markdown: markdown(source, activity, &unlinked),
            companies,
            contacts,
            occurred: activity.occurred,
        })
    }
}

/// Ledger rows as a caller may read them: without an activity's body and
/// internal notes, which only the write needs. The note is what its readers
/// see, and it can be unshared or deleted; the ledger's copy could not be.
pub(in crate::domain::service) fn without_note_text(
    mut rows: Vec<ImportEntity>,
) -> Vec<ImportEntity> {
    for row in &mut rows {
        let activity = row
            .metadata
            .pointer_mut("/object")
            .filter(|object| object["type"] == "activity")
            .and_then(|object| object["value"].as_object_mut());
        if let Some(activity) = activity {
            activity.remove("body");
            activity.remove("internalNotes");
        }
    }
    rows
}

/// The ledger kinds of a source's logged activities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::domain::service) struct ActivityKinds {
    pub email: ImportKind,
    pub note: ImportKind,
    pub meeting: ImportKind,
}

impl ActivityKinds {
    /// The ledger kind of one kind of activity.
    pub(in crate::domain::service) fn of(self, kind: CrmActivityKind) -> ImportKind {
        match kind {
            CrmActivityKind::Email => self.email,
            CrmActivityKind::Note => self.note,
            CrmActivityKind::Meeting => self.meeting,
        }
    }

    pub(super) fn all(self) -> [ImportKind; 3] {
        [self.email, self.note, self.meeting]
    }
}

/// What a logged activity was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub(in crate::domain::service) enum CrmActivityKind {
    /// A logged email.
    Email,
    /// A note.
    Note,
    /// A meeting.
    Meeting,
}

/// One labelled fact a note lists under its heading (`From`, `Start`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::domain::service) struct NoteLine {
    pub label: String,
    pub value: String,
}

/// A planned contact or company an activity is filed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::domain::service) struct ActivityRecord {
    /// Its plan key.
    pub key: String,
    /// Its title in the plan, named in the note when it cannot be linked.
    pub title: String,
}

/// A deal an activity is filed under, kept in the note by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::domain::service) struct ActivityDeal {
    pub title: String,
    /// Its page in the source.
    pub url: Option<String>,
}

/// A logged activity's note, as planned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::domain::service) struct ActivityPlan {
    pub kind: CrmActivityKind,
    /// Where it comes from, with its id there.
    pub source: String,
    /// When it happened.
    pub occurred: Option<chrono::DateTime<chrono::Utc>>,
    /// The login email of whoever logged it.
    pub author: Option<String>,
    /// Further facts the note lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<NoteLine>,
    /// Its body as text.
    pub body: Option<String>,
    /// A meeting's internal notes as text.
    pub internal_notes: Option<String>,
    /// Files attached to it, left in the source.
    #[serde(default)]
    pub attachments: u32,
    /// Contacts to link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<ActivityRecord>,
    /// Companies to link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companies: Vec<ActivityRecord>,
    /// Deals to name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deals: Vec<ActivityDeal>,
    /// Contacts and companies the plan did not hold, by their source id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved: Vec<String>,
}

/// The note's content: a heading that says what the activity was and where
/// it came from, the facts HubSpot held about it, then its body.
/// `unlinked` names the contacts and companies the note could not be filed
/// under.
fn markdown(source: ImportSource, activity: &ActivityPlan, unlinked: &[String]) -> String {
    let source_name = source.label();
    let kind = activity.kind.as_ref();
    let mut heading = format!("**{source_name} {kind}**");
    if let Some(occurred) = activity.occurred {
        heading.push_str(&format!(" · {}", when(occurred)));
    }

    let mut facts: Vec<(String, String)> = Vec::new();
    if let Some(author) = &activity.author {
        facts.push(("Logged by".into(), author.clone()));
    }
    for line in &activity.lines {
        facts.push((line.label.clone(), line.value.clone()));
    }
    if !activity.deals.is_empty() {
        let deals: Vec<String> = activity
            .deals
            .iter()
            .map(|deal| match &deal.url {
                Some(url) => format!("[{}]({url})", link_text(&deal.title)),
                None => deal.title.clone(),
            })
            .collect();
        facts.push(("Deals".into(), deals.join(", ")));
    }
    if !unlinked.is_empty() {
        facts.push(("Not linked in Macro".into(), unlinked.join(", ")));
    }
    if activity.attachments > 0 {
        facts.push((
            format!("Attachments left in {source_name}"),
            activity.attachments.to_string(),
        ));
    }
    facts.push(("Source".into(), activity.source.clone()));

    let mut note = heading;
    note.push_str("\n\n");
    for (label, value) in facts {
        note.push_str(&format!("- {label}: {value}\n"));
    }
    note.push_str("\n---\n\n");
    match &activity.body {
        Some(body) => note.push_str(body),
        None => note.push_str(&format!(
            "_{source_name} returned no body for this {kind}._"
        )),
    }
    if let Some(internal) = &activity.internal_notes {
        note.push_str("\n\n## Internal notes\n\n");
        note.push_str(internal);
    }
    note.push('\n');
    note
}

/// A moment as a note states it.
pub(in crate::domain::service) fn when(moment: chrono::DateTime<chrono::Utc>) -> String {
    moment.format("%-d %b %Y, %H:%M UTC").to_string()
}

/// `title` as a markdown link's text.
fn link_text(title: &str) -> String {
    title.replace('[', "(").replace(']', ")")
}
