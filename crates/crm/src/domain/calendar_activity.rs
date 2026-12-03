//! Only source-certified shared meetings create CRM history.

use uuid::Uuid;

/// Opaque, stable identity for a meeting and one CRM record.
/// No calendar UID, attendee, or title enters the activity row.
pub fn meeting_record_source(meeting_uid: &str, team: Uuid, kind: &str, record: Uuid) -> Uuid {
    let meeting = Uuid::new_v5(&Uuid::NAMESPACE_OID, meeting_uid.as_bytes());
    Uuid::new_v5(
        &meeting,
        format!("crm-calendar:{team}:{kind}:{record}").as_bytes(),
    )
}

/// Opaque key for an already normalized attendee address; no address is persisted.
pub(crate) fn attendee_source(email: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("crm-calendar-attendee:{email}").as_bytes(),
    )
}

/// Durable calendar delivery and bounded, authorized CRM projection work.
pub trait CalendarActivityStore: Send + Sync {
    /// Commit a source receipt before acknowledging its topic offset.
    fn enqueue(
        &self,
        event_id: Uuid,
        owner_id: &str,
    ) -> impl Future<Output = Result<(), rootcause::Report>> + Send;

    /// Process at most one due page; source authorization and activity commit together.
    fn process_next(&self) -> impl Future<Output = Result<bool, rootcause::Report>> + Send;
}

/// CRM entities whose meeting history is projected.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MeetingRecord {
    Company(Uuid),
    Contact(Uuid),
}

pub(crate) fn meeting_activity(
    meeting_uid: &str,
    team: Uuid,
    record: MeetingRecord,
    at: chrono::DateTime<chrono::Utc>,
) -> activity::Activity {
    let (kind, entity_type, id) = match record {
        MeetingRecord::Company(id) => ("company", activity::EntityType::CrmCompany, id),
        MeetingRecord::Contact(id) => ("contact", activity::EntityType::CrmContact, id),
    };
    activity::Activity::attributed(
        meeting_record_source(meeting_uid, team, kind, id),
        0,
        activity::Attribution::direct(activity::Actor::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID)),
        entity_type,
        id.to_string(),
        activity::CommonAction::Edited,
        at,
    )
}
