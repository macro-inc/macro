use std::str::FromStr;

use chrono_tz::Tz;
use serde::Serialize;

#[cfg(test)]
mod test;

/// Where a person's time zone came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub enum TimeZoneSource {
    /// The default time zone the person chose in calendar settings.
    Setting,
    /// Their primary calendar's zone, used while they have chosen none.
    PrimaryCalendar,
}

impl TimeZoneSource {
    /// The name traces record.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Setting => "setting",
            Self::PrimaryCalendar => "primary_calendar",
        }
    }
}

/// The one answer to "what is this person's time zone", for every reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ResolvedTimeZone {
    /// The IANA zone.
    #[cfg_attr(feature = "schema", schema(value_type = String, example = "America/New_York"))]
    pub time_zone: Tz,
    /// Where it came from.
    pub source: TimeZoneSource,
}

/// What storage holds about a person's zone, read in one statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeZoneFacts {
    /// The zone the person chose, as stored.
    pub setting: Option<String>,
    /// Their primary calendar's zone, as the provider reported it.
    pub primary_calendar: Option<String>,
    /// Whether the person wants to be asked when their device's zone differs.
    pub ask_to_update: bool,
}

impl TimeZoneFacts {
    /// The person's own setting, else their primary calendar's zone. A zone
    /// that is not an IANA name counts as unset, so a stored name a later
    /// tz database no longer knows falls back to the calendar's.
    pub fn resolve(&self) -> Option<ResolvedTimeZone> {
        person_time_zone(self.setting.as_deref(), self.primary_calendar.as_deref())
    }

    /// What calendar settings show and edit.
    pub fn settings(&self) -> TimeZoneSettings {
        TimeZoneSettings {
            time_zone: self.resolve(),
            ask_to_update: self.ask_to_update,
        }
    }
}

fn person_time_zone(
    setting: Option<&str>,
    primary_calendar: Option<&str>,
) -> Option<ResolvedTimeZone> {
    let chosen = parse(setting).map(|time_zone| ResolvedTimeZone {
        time_zone,
        source: TimeZoneSource::Setting,
    });
    chosen.or_else(|| {
        parse(primary_calendar).map(|time_zone| ResolvedTimeZone {
            time_zone,
            source: TimeZoneSource::PrimaryCalendar,
        })
    })
}

fn parse(zone: Option<&str>) -> Option<Tz> {
    zone.and_then(|zone| Tz::from_str(zone).ok())
}

/// What storage holds about the zones a calendar reminder could show its
/// clock times in, read with the reminder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReminderTimeZones {
    /// The zone the recipient chose, as stored.
    pub recipient_setting: Option<String>,
    /// The recipient's primary calendar's zone, as the provider reported it.
    pub recipient_primary_calendar: Option<String>,
    /// The event's own zone: the organizer's or a booking guest's, not
    /// necessarily the recipient's.
    pub event: Option<String>,
    /// The zone of the calendar holding the event.
    pub calendar: Option<String>,
}

impl ReminderTimeZones {
    /// The recipient's zone, as [`TimeZoneFacts::resolve`] answers it, so the
    /// reminder reads like their calendar; the event's, else its calendar's,
    /// only while the recipient has none.
    pub fn resolve(&self) -> Option<ReminderTimeZone> {
        let recipient = person_time_zone(
            self.recipient_setting.as_deref(),
            self.recipient_primary_calendar.as_deref(),
        )
        .map(|resolved| ReminderTimeZone {
            time_zone: resolved.time_zone,
            source: ReminderTimeZoneSource::Recipient(resolved.source),
        });
        recipient
            .or_else(|| {
                parse(self.event.as_deref()).map(|time_zone| ReminderTimeZone {
                    time_zone,
                    source: ReminderTimeZoneSource::Event,
                })
            })
            .or_else(|| {
                parse(self.calendar.as_deref()).map(|time_zone| ReminderTimeZone {
                    time_zone,
                    source: ReminderTimeZoneSource::Calendar,
                })
            })
    }
}

/// The zone a calendar reminder shows its clock times in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReminderTimeZone {
    /// The IANA zone.
    pub time_zone: Tz,
    /// Where it came from.
    pub source: ReminderTimeZoneSource,
}

/// Where a calendar reminder's zone came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReminderTimeZoneSource {
    /// The recipient's own zone.
    Recipient(TimeZoneSource),
    /// The event's zone.
    Event,
    /// The zone of the calendar holding the event.
    Calendar,
}

impl ReminderTimeZoneSource {
    /// The name traces record.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recipient(source) => source.as_str(),
            Self::Event => "event",
            Self::Calendar => "calendar",
        }
    }
}

/// A person's time zone as calendar settings show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TimeZoneSettings {
    /// Their zone, absent while neither a setting nor a primary calendar names
    /// one.
    pub time_zone: Option<ResolvedTimeZone>,
    /// Whether to ask when the device's zone differs.
    pub ask_to_update: bool,
}

/// What a settings change does to the stored zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeZoneUpdate {
    /// Leave it as it is.
    #[default]
    Keep,
    /// Store this zone as theirs.
    Set(Tz),
    /// Forget it, so their primary calendar's zone answers again.
    Clear,
}

/// A change to a person's time zone settings; an absent field is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeZoneSettingsChange {
    /// What happens to the stored zone.
    pub time_zone: TimeZoneUpdate,
    /// Whether to ask when the device's zone differs.
    pub ask_to_update: Option<bool>,
}

/// The value is not an IANA time zone name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a time zone must be an IANA time zone name")]
pub struct InvalidTimeZone;

/// Parse an IANA time zone name, such as `America/New_York`.
pub fn parse_time_zone(value: &str) -> Result<Tz, InvalidTimeZone> {
    Tz::from_str(value).map_err(|_| InvalidTimeZone)
}
