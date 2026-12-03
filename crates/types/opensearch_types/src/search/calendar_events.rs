//! Calendar event search types.

/// Calendars whose events count as organized by the people who made them
/// there. Google names a group calendar as the organizer of every event made
/// on it, whoever made it, so on those events the creator names the person.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OrganizerCalendars {
    /// The calendars, as Google names them as an event's organizer.
    pub calendars: Vec<String>,
    /// The people whose events on `calendars` count, by address.
    pub creators: Vec<String>,
}

impl OrganizerCalendars {
    /// Whether no event can count: no calendar, or nobody who made one.
    pub fn is_empty(&self) -> bool {
        self.calendars.is_empty() || self.creators.is_empty()
    }

    /// The same calendars and creators, lowercased as they are indexed.
    pub fn lowercased(self) -> Self {
        Self {
            calendars: lowercased(self.calendars),
            creators: lowercased(self.creators),
        }
    }
}

fn lowercased(addresses: Vec<String>) -> Vec<String> {
    addresses
        .into_iter()
        .map(|address| address.to_lowercase())
        .collect()
}
