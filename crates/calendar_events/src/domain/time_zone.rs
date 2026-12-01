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
        let chosen = parse(self.setting.as_deref()).map(|time_zone| ResolvedTimeZone {
            time_zone,
            source: TimeZoneSource::Setting,
        });
        chosen.or_else(|| {
            parse(self.primary_calendar.as_deref()).map(|time_zone| ResolvedTimeZone {
                time_zone,
                source: TimeZoneSource::PrimaryCalendar,
            })
        })
    }

    /// What calendar settings show and edit.
    pub fn settings(&self) -> TimeZoneSettings {
        TimeZoneSettings {
            time_zone: self.resolve(),
            ask_to_update: self.ask_to_update,
        }
    }
}

fn parse(zone: Option<&str>) -> Option<Tz> {
    zone.and_then(|zone| Tz::from_str(zone).ok())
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
