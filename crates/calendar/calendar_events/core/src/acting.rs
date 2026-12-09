//! The clicker's connected inboxes, owned directly or linked through
//! `macro_user_links`.

use uuid::Uuid;

use super::models::{CalendarAttendee, CalendarEvent, CalendarProvider, ViewerCapabilities};

/// How the requester holds a connected inbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InboxOwnership {
    /// The requester owns the inbox directly (`email_links.macro_id = requester`).
    #[default]
    Own,
    /// The inbox is linked under the requester (`macro_user_links.primary_macro_id = requester`).
    Linked,
}

impl InboxOwnership {
    /// Span attribute label for this inbox relationship.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Linked => "linked",
        }
    }
}

/// One connected inbox the clicker acts through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedInbox {
    /// The inbox's email link. Every copy of an event synced through the
    /// inbox carries it as its source link.
    pub link_id: Uuid,
    /// The inbox's address.
    pub email: String,
    /// The provider the inbox's calendar syncs from.
    pub provider: CalendarProvider,
    /// Provider ids of the calendars the inbox can write. Google names the
    /// calendar an event was created on as its organizer, so an event made
    /// on a secondary calendar is organized by that calendar's id, not the
    /// inbox's address.
    pub writable_calendar_ids: Vec<String>,
    /// Whether the requester owns this inbox directly or linked it through
    /// `macro_user_links`.
    pub ownership: InboxOwnership,
}

impl OwnedInbox {
    /// Whether the requester owns this inbox directly.
    pub fn is_own(&self) -> bool {
        self.ownership == InboxOwnership::Own
    }

    /// Whether an attendee address is this inbox's.
    pub fn matches(&self, email: &str) -> bool {
        self.email.eq_ignore_ascii_case(email)
    }

    /// Whether this inbox organizes an event with this organizer: its own
    /// address, or a calendar it can write. Google lets whoever can write the
    /// organizer's calendar change the event as its organizer, from any of
    /// their copies.
    pub fn organizes(&self, organizer_email: &str) -> bool {
        self.matches(organizer_email)
            || self
                .writable_calendar_ids
                .iter()
                .any(|id| id.eq_ignore_ascii_case(organizer_email))
    }

    /// The calendars this inbox can write that are Google group calendars
    /// (the secondary calendars a person makes), never one whose id is a
    /// person's address. A colleague's primary calendar shared with edit
    /// rights is writable too, but its id is the colleague's address.
    pub fn group_calendars(&self) -> impl Iterator<Item = &str> {
        self.writable_calendar_ids
            .iter()
            .map(String::as_str)
            .filter(|id| is_google_group_calendar(id))
    }
}

/// The domain of every Google group calendar's id.
const GOOGLE_GROUP_CALENDAR_DOMAIN: &str = "@group.calendar.google.com";

/// Whether a calendar id is a Google group calendar's.
fn is_google_group_calendar(id: &str) -> bool {
    id.len()
        .checked_sub(GOOGLE_GROUP_CALENDAR_DOMAIN.len())
        .and_then(|start| id.get(start..))
        .is_some_and(|domain| domain.eq_ignore_ascii_case(GOOGLE_GROUP_CALENDAR_DOMAIN))
}

/// The organizers of the events a person made, as a reader outside the
/// calendar asks for them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnOrganizers {
    /// The address of each of the person's own inboxes.
    pub addresses: Vec<String>,
    /// The Google group calendars those inboxes can write. Google names the
    /// group calendar as the organizer of an event made on it, whoever made
    /// it, so such an event is the person's only when its creator is one of
    /// `addresses`.
    pub group_calendars: Vec<String>,
}

impl OwnOrganizers {
    /// The organizers of the events the requester's own `inboxes` made.
    /// Linked inboxes (`macro_user_links`) organize nothing for `from:me`.
    pub fn of(inboxes: &[OwnedInbox]) -> Self {
        let own = || inboxes.iter().filter(|inbox| inbox.is_own());
        Self {
            addresses: own().map(|inbox| inbox.email.clone()).collect(),
            group_calendars: own()
                .flat_map(OwnedInbox::group_calendars)
                .map(str::to_string)
                .collect(),
        }
    }
}

/// The clicker's connected inboxes, owned directly or linked under their main
/// account through `macro_user_links`.
///
/// These are the addresses the user may RSVP as. Each copy of an event syncs
/// through one inbox, and the clicker relates to that copy only through it:
/// its attendee row is the one a viewer sees marked `(you)`, and whether it
/// organizes or attends decides what the clicker may do with the copy. The
/// set is non-empty, lowercased, and deduplicated. Constructors only accept
/// inboxes the requester owns (`email_links.macro_id = requester`) or has
/// linked (`macro_user_links.primary_macro_id = requester`), never another
/// person's unlinked inbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorInboxes {
    inboxes: Vec<OwnedInbox>,
}

impl ActorInboxes {
    /// Normalize the requester's owned and linked inboxes.
    ///
    /// Returns `None` when the requester has no connected inbox. RSVP
    /// treats that as [`super::ports::CalendarMutationError::NotAttendee`].
    /// Display leaves provider `is_self` flags untouched.
    pub fn from_owned(owned_inboxes: Vec<OwnedInbox>) -> Option<Self> {
        let mut inboxes: Vec<OwnedInbox> = owned_inboxes
            .into_iter()
            .map(|inbox| OwnedInbox {
                email: inbox.email.to_ascii_lowercase(),
                ..inbox
            })
            .filter(|inbox| !inbox.email.is_empty())
            .collect();
        inboxes.sort_by(|left, right| {
            (left.link_id, !left.is_own(), &left.email).cmp(&(
                right.link_id,
                !right.is_own(),
                &right.email,
            ))
        });
        inboxes.dedup_by_key(|inbox| inbox.link_id);
        inboxes
            .sort_by(|left, right| (&left.email, left.link_id).cmp(&(&right.email, right.link_id)));
        if inboxes.is_empty() {
            None
        } else {
            Some(Self { inboxes })
        }
    }

    /// A single Google inbox for fixtures.
    #[cfg(any(test, feature = "test-utils"))]
    #[doc(hidden)]
    pub fn sole(email: impl Into<String>) -> Self {
        Self {
            inboxes: vec![OwnedInbox {
                link_id: Uuid::nil(),
                email: email.into().to_ascii_lowercase(),
                provider: CalendarProvider::Google,
                writable_calendar_ids: Vec::new(),
                ownership: InboxOwnership::Own,
            }],
        }
    }

    /// Restrict to inboxes the requester owns directly (`email_links.macro_id = requester`).
    pub fn owned(&self) -> Option<Self> {
        let inboxes: Vec<OwnedInbox> = self
            .inboxes
            .iter()
            .filter(|inbox| inbox.is_own())
            .cloned()
            .collect();
        (!inboxes.is_empty()).then_some(Self { inboxes })
    }

    /// Whether an attendee address belongs to the actor.
    pub fn matches(&self, email: &str) -> bool {
        self.inboxes.iter().any(|inbox| inbox.matches(email))
    }

    /// Restrict a response to one address already verified as owned by or
    /// linked to the requester.
    pub(crate) fn select(&self, email: &str) -> Option<Self> {
        let inboxes: Vec<OwnedInbox> = self
            .inboxes
            .iter()
            .filter(|inbox| inbox.matches(email))
            .cloned()
            .collect();
        (!inboxes.is_empty()).then_some(Self { inboxes })
    }

    /// The actor's inbox a copy syncs through, by the copy's source link.
    /// `None` when the actor neither owns nor has linked it.
    pub fn inbox(&self, link_id: Uuid) -> Option<&OwnedInbox> {
        self.inboxes.iter().find(|inbox| inbox.link_id == link_id)
    }

    /// The actor's directly owned inbox a copy syncs through, excluding
    /// linked inboxes.
    pub fn own_inbox(&self, link_id: Uuid) -> Option<&OwnedInbox> {
        self.inbox(link_id).filter(|inbox| inbox.is_own())
    }

    /// The actor acting through the inbox a copy syncs through; see
    /// [`Self::inbox`].
    pub(crate) fn through(&self, link_id: Uuid) -> Option<Self> {
        self.inbox(link_id).map(|inbox| Self {
            inboxes: vec![inbox.clone()],
        })
    }

    /// The actor acting only through a directly owned inbox a copy syncs
    /// through; see [`Self::own_inbox`].
    pub(crate) fn through_owned(&self, link_id: Uuid) -> Option<Self> {
        self.own_inbox(link_id).map(|inbox| Self {
            inboxes: vec![inbox.clone()],
        })
    }

    /// Representative responding inbox for telemetry: prefers the inbox
    /// matching `preferred_link_id`, then an owned inbox, then the first match.
    pub(crate) fn primary_for(&self, preferred_link_id: Uuid) -> Option<&OwnedInbox> {
        self.inbox(preferred_link_id)
            .or_else(|| self.inboxes.iter().find(|inbox| inbox.is_own()))
            .or_else(|| self.inboxes.first())
    }

    /// Set `is_self` on the rows of the inbox the copy synced through
    /// `link_id` belongs to and clear it on every other row.
    pub fn mark_attendees(&self, attendees: &mut [CalendarAttendee], link_id: Uuid) {
        let inbox = self.inbox(link_id);
        for attendee in attendees {
            attendee.is_self = inbox.is_some_and(|inbox| inbox.matches(&attendee.email));
        }
    }

    /// Mark the actor's attendee rows on the copy of an event synced through
    /// `link_id` and resolve what the actor may do with it.
    pub fn mark_event(&self, event: &mut CalendarEvent, link_id: Uuid) {
        self.mark_attendees(&mut event.attendees, link_id);
        event.viewer_can = ViewerCapabilities::for_event(event, self.inbox(link_id));
    }

    /// Iterate the normalized addresses.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.inboxes.iter().map(|inbox| inbox.email.as_str())
    }
}

#[cfg(test)]
mod test;
