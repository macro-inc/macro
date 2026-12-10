//! A CRM contact's manually entered and CSV-imported phone numbers.

use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub use phone_number::PhoneNumber;
use serde::Serialize;
use uuid::Uuid;

use super::model::CrmError;

/// Normal submission/CSV limit. Larger accumulated sets can be replaced without growing.
pub const MAX_CONTACT_PHONES: usize = 10;

/// Shared backend/web rollout key. Enable only after all servers understand phone storage.
pub const CONTACT_PHONES_FLAG: &str = "enable-crm-phone-numbers";
/// Global service evaluation identity, independent of the caller's authorization.
pub const CONTACT_PHONES_FLAGS_CONTEXT: &str = "crm-phone-numbers";

/// Rollout policy for every manual and imported phone write, separate from access.
#[async_trait::async_trait]
pub trait ContactPhonesGate: std::fmt::Debug + Send + Sync {
    /// A missing evaluation is off. A failed one is neither on nor off:
    /// [`CrmError::ContactPhonesAvailabilityUnknown`], so the caller can try again.
    async fn enabled(&self) -> Result<bool, CrmError>;
}

/// Default-off snapshot owned and refreshed by the service composition root.
#[derive(Clone, Debug, Default)]
pub struct ContactPhonesRollout(Arc<AtomicBool>);

impl ContactPhonesRollout {
    /// Whether a new manual or imported phone write may proceed.
    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Apply the feature flag evaluation, returning the previous value.
    pub fn set(&self, enabled: bool) -> bool {
        self.0.swap(enabled, Ordering::Relaxed)
    }
}

#[async_trait::async_trait]
impl ContactPhonesGate for ContactPhonesRollout {
    async fn enabled(&self) -> Result<bool, CrmError> {
        Ok(self.enabled())
    }
}

/// Where a contact's number came from.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    utoipa::ToSchema,
    strum::AsRefStr,
    strum::EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum PhoneSource {
    /// Typed on the contact.
    Manual,
    /// A CSV import.
    Csv,
}

/// One of a contact's numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ContactPhone {
    /// E.164: `+`, the country code and the number.
    #[schema(value_type = String)]
    pub phone: PhoneNumber,
    /// Where the number came from.
    pub source: PhoneSource,
}

/// Parse numbers a person typed, in order, dropping repeats. A number must
/// fall in a range its country assigns, by the phone field's rule
/// ([`PhoneNumber::is_valid`]), unless the contact already has it (`saved`):
/// numbers stored before that rule stay keepable. The error says which entry
/// is refused, by position: the value itself is personal data and errors are
/// recorded on spans.
pub fn parse_contact_phones(
    phones: &[String],
    saved: &[String],
) -> Result<Vec<PhoneNumber>, CrmError> {
    parse_contact_phones_with_limit(phones, MAX_CONTACT_PHONES, saved)
}

/// A merge can retain more numbers than a manual edit adds; those values remain editable.
pub(crate) fn parse_contact_phones_with_limit(
    phones: &[String],
    limit: usize,
    saved: &[String],
) -> Result<Vec<PhoneNumber>, CrmError> {
    let mut parsed: Vec<PhoneNumber> = Vec::new();
    for (index, text) in phones.iter().enumerate() {
        let phone = PhoneNumber::parse(text).ok_or_else(|| {
            CrmError::InvalidRequest(format!(
                "Phone number {} is not a number with its country code, starting with +",
                index + 1
            ))
        })?;
        if !phone.is_valid() && !saved.iter().any(|kept| kept == phone.as_str()) {
            return Err(CrmError::InvalidRequest(format!(
                "Phone number {} is not a valid number for its country code.",
                index + 1
            )));
        }
        if parsed.contains(&phone) {
            continue;
        }
        // Bound distinct values before allocating another entry.
        if parsed.len() == limit {
            return Err(CrmError::InvalidRequest(format!(
                "A contact holds at most {limit} phone numbers."
            )));
        }
        parsed.push(phone);
    }
    Ok(parsed)
}

/// Contact phone storage, scoped to the owning team like the contact itself.
pub trait ContactPhonesRepository: Send + Sync + 'static {
    /// The contact's numbers, oldest first; `None` when the team cannot see
    /// the contact (hidden ones need `include_hidden`).
    fn contact_phones(
        &self,
        team_id: &Uuid,
        contact_id: &Uuid,
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<Vec<ContactPhone>>, CrmError>> + Send;

    /// Replace the contact's numbers with `phones`. Numbers it keeps keep
    /// their source; new ones are [`PhoneSource::Manual`].
    fn set_contact_phones(
        &self,
        team_id: &Uuid,
        contact_id: &Uuid,
        phones: &[PhoneNumber],
        include_hidden: bool,
    ) -> impl Future<Output = Result<Option<Vec<ContactPhone>>, CrmError>> + Send;

    /// Add numbers from `source` to the team's contacts, keeping any already
    /// there. Contacts outside the team are skipped. Returns how many were new.
    fn add_contact_phones(
        &self,
        team_id: &Uuid,
        phones: &[(Uuid, PhoneNumber)],
        source: PhoneSource,
        include_hidden: bool,
    ) -> impl Future<Output = Result<u64, CrmError>> + Send {
        self.add_contact_phones_for_viewer(team_id, phones, source, include_hidden, None)
    }

    /// [`Self::add_contact_phones`] restricted to contacts (and optional parent
    /// companies) visible to `actor`.
    fn add_contact_phones_for_viewer(
        &self,
        team_id: &Uuid,
        phones: &[(Uuid, PhoneNumber)],
        source: PhoneSource,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> impl Future<Output = Result<u64, CrmError>> + Send;
}

#[cfg(test)]
mod test;
