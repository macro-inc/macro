//! Logged emails, notes and meetings, with the contacts, companies and deals
//! each is filed under.

use connectors::ApiConnectionsService;
use strum::IntoEnumIterator;
use tracing::Instrument;

use super::wire::{Page, WireInlineLink, WireObject};
use super::{Client, HubspotRead, Record, list, text};
use crate::domain::{
    Activity, ActivityBody, ActivityDetail, ActivityType, HubspotError, ObjectType, ReadProgress,
    RecordId,
};

/// Properties read per activity type. Nothing else is requested.
pub(super) fn properties(activity: ActivityType) -> &'static str {
    match activity {
        ActivityType::Email => {
            "hs_timestamp,hs_createdate,hubspot_owner_id,hs_attachment_ids,hs_email_subject,hs_email_text,hs_email_html,hs_email_direction,hs_email_from_email,hs_email_to_email"
        }
        ActivityType::Note => {
            "hs_timestamp,hs_createdate,hubspot_owner_id,hs_attachment_ids,hs_note_body"
        }
        ActivityType::Meeting => {
            "hs_timestamp,hs_createdate,hubspot_owner_id,hs_attachment_ids,hs_meeting_title,hs_meeting_body,hs_internal_meeting_notes,hs_meeting_start_time,hs_meeting_end_time,hs_meeting_location,hs_meeting_outcome"
        }
    }
}

/// An activity as listed: its record, the ids inline per associated type, and
/// the types whose inline page was not the last.
struct Listed {
    record: Record,
    contacts: Vec<RecordId>,
    companies: Vec<RecordId>,
    deals: Vec<RecordId>,
    more: Vec<ObjectType>,
}

impl Listed {
    fn links(&mut self, to: ObjectType) -> &mut Vec<RecordId> {
        match to {
            ObjectType::Contact => &mut self.contacts,
            ObjectType::Company => &mut self.companies,
            ObjectType::Deal => &mut self.deals,
        }
    }
}

/// Add `id` once, keeping first-seen order.
fn add(ids: &mut Vec<RecordId>, id: RecordId) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

fn detail(activity: ActivityType, record: &mut Record) -> ActivityDetail {
    match activity {
        ActivityType::Email => ActivityDetail::Email {
            subject: record.take("hs_email_subject"),
            direction: record.take("hs_email_direction"),
            from: record.take("hs_email_from_email"),
            to: list(record.take("hs_email_to_email")),
        },
        ActivityType::Note => ActivityDetail::Note,
        ActivityType::Meeting => ActivityDetail::Meeting {
            title: record.take("hs_meeting_title"),
            internal_notes: record.take("hs_internal_meeting_notes"),
            start: record.take("hs_meeting_start_time"),
            end: record.take("hs_meeting_end_time"),
            location: record.take("hs_meeting_location"),
            outcome: record.take("hs_meeting_outcome"),
        },
    }
}

/// The body HubSpot holds for the activity. An email's plain text is
/// preferred: its HTML is only there for emails sent from HubSpot.
fn body(activity: ActivityType, record: &mut Record) -> Option<ActivityBody> {
    match activity {
        ActivityType::Email => {
            let html = record.take("hs_email_html");
            record
                .take("hs_email_text")
                .map(ActivityBody::Text)
                .or(html.map(ActivityBody::Html))
        }
        ActivityType::Note => record.take("hs_note_body").map(ActivityBody::Html),
        ActivityType::Meeting => record.take("hs_meeting_body").map(ActivityBody::Html),
    }
}

impl<S: ApiConnectionsService> Client<S> {
    /// Every logged email, note and meeting. A type the grant may not read
    /// is left out with a warning; any other failure fails the read.
    pub(super) async fn activities(
        &self,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Vec<Activity>, HubspotError> {
        let mut activities = Vec::new();
        for activity in ActivityType::iter() {
            let read = self
                .activities_of(activity, activities.len(), progress)
                .instrument(tracing::info_span!(
                    "import.hubspot.read.activities",
                    kind = activity.as_ref()
                ))
                .await;
            match read {
                Ok(read) => activities.extend(read),
                Err(HubspotError::MissingScope(_) | HubspotError::Upstream { status: 403, .. }) => {
                    self.warn(format!(
                        "HubSpot did not allow reading {}, so they stay in HubSpot.",
                        activity.plural()
                    ));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(activities)
    }

    /// One type's activities, following an activity's associations past the
    /// inline page. `before` activities of other types were read already.
    async fn activities_of(
        &self,
        activity: ActivityType,
        before: usize,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Vec<Activity>, HubspotError> {
        let mut listed: Vec<Listed> = Vec::new();
        self.pages(&HubspotRead::Activities(activity), |page| {
            for value in page {
                let Ok(wire) = serde_json::from_value::<WireObject>(value) else {
                    self.warn(format!("Skipped an unreadable HubSpot {activity}."));
                    continue;
                };
                let Ok(id) = RecordId::try_from(wire.id) else {
                    self.warn(format!("Skipped a HubSpot {activity} with a malformed id."));
                    continue;
                };
                let mut one = Listed {
                    record: Record {
                        id,
                        properties: wire
                            .properties
                            .into_iter()
                            .filter_map(|(name, value)| Some((name, text(value)?)))
                            .collect(),
                    },
                    contacts: Vec::new(),
                    companies: Vec::new(),
                    deals: Vec::new(),
                    more: Vec::new(),
                };
                for to in ObjectType::iter() {
                    let Some(inline) = wire.associations.get(to.plural()) else {
                        continue;
                    };
                    inline_ids(inline, one.links(to));
                    // The inline page's cursor belongs to the v3 list, not to
                    // v4's association endpoint: read v4 from its start.
                    if inline
                        .paging
                        .as_ref()
                        .and_then(|paging| paging.next.as_ref())
                        .is_some()
                    {
                        one.more.push(to);
                    }
                }
                listed.push(one);
            }
            progress(ReadProgress {
                activities: before + listed.len(),
                ..ReadProgress::default()
            });
        })
        .await?;

        let mut activities = Vec::with_capacity(listed.len());
        for mut one in listed {
            for to in std::mem::take(&mut one.more) {
                let read = HubspotRead::ActivityLinks {
                    from: activity,
                    id: one.record.id.clone(),
                    to,
                };
                for link in self.links(&read).await? {
                    if let Ok(id) = RecordId::try_from(link.to_object_id) {
                        add(one.links(to), id);
                    }
                }
            }
            let Listed {
                mut record,
                contacts,
                companies,
                deals,
                ..
            } = one;
            let attachments = list(record.take("hs_attachment_ids")).len();
            activities.push(Activity {
                detail: detail(activity, &mut record),
                body: body(activity, &mut record),
                occurred: record.take("hs_timestamp"),
                logged: record.take("hs_createdate"),
                owner: record.owner(),
                attachments: u32::try_from(attachments).unwrap_or(u32::MAX),
                contacts,
                companies,
                deals,
                id: record.id,
            });
        }
        Ok(activities)
    }
}

fn inline_ids(inline: &Page<WireInlineLink>, ids: &mut Vec<RecordId>) {
    for link in &inline.results {
        if let Ok(id) = RecordId::try_from(link.id.clone()) {
            add(ids, id);
        }
    }
}
