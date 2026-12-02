//! Narrow source-certified meeting facts for team CRM activity.

use std::collections::BTreeSet;

use super::{TeamCalendarContent, TeamCalendarSharing, TeamSourceOccurrence, service::project};
use crate::domain::models::EventType;

/// A current source entitlement, or an unready source that must be retried.
#[derive(Debug, PartialEq, Eq)]
pub enum SharedMeetingRead {
    /// No currently authorized shared meeting exists.
    Denied,
    /// A provider source exists but its certification or snapshot is not ready.
    Pending,
    /// Only attendee addresses from the exact authorized provider snapshots.
    Ready {
        /// Provider meeting UID, used only to derive opaque stable activity IDs.
        meeting_uid: String,
        /// Distinct normalized attendee addresses; no event content or busy signal.
        attendee_emails: Vec<String>,
    },
}

/// Calendar-owned authorization held through a caller's activity transaction.
pub trait SharedCalendarMeetingSource: Send + Sync {
    /// Opaque database transaction supplied by the composition root.
    type Transaction: Send;

    /// Read current team-shared source facts and retain their authorization locks.
    fn read_shared_meeting(
        &self,
        transaction: &mut Self::Transaction,
        event_id: uuid::Uuid,
        owner_id: &str,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<SharedMeetingRead, rootcause::Report>> + Send;
}

/// Extract only the attendees of details the normal team projection shows.
/// Any private exception remains opaque even on an otherwise public series.
pub(crate) fn meeting_attendees(sources: &[TeamSourceOccurrence]) -> Option<Vec<String>> {
    let mut attendees = BTreeSet::new();
    for source in sources {
        if source.event.event_type != EventType::Default {
            continue;
        }
        if let Some(item) = project(source, TeamCalendarSharing::All, &[])
            && let TeamCalendarContent::Details { details } = item.content
        {
            for attendee in details.attendees {
                attendees.insert(attendee.email.trim().to_ascii_lowercase());
                if attendees.len() > 200 {
                    return None;
                }
            }
        }
    }
    Some(
        attendees
            .into_iter()
            .filter(|email| email.contains('@'))
            .collect(),
    )
}
