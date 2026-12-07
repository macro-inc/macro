//! The people a name typed into a search operator names, read from the
//! viewer's contact directory by the contact search's "named by" rule.

use std::sync::Arc;

use contacts_core::models::people::{NamedPeopleQuery, PeopleSearchLimit};
use contacts_core::ports::PeopleNamingService;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

use search_service_core::operator_names::SearchPeopleNames;

#[cfg(test)]
mod test;

/// [`SearchPeopleNames`] over the directory reads the app composes, so a
/// name names the same people as `contactsNamedBy` does for that viewer.
pub struct ContactsPeopleNames<R>(pub Arc<R>);

#[async_trait::async_trait]
impl<R: PeopleNamingService> SearchPeopleNames for ContactsPeopleNames<R> {
    async fn people_named(
        &self,
        viewer: MacroUserIdStr<'_>,
        name: &str,
        limit: usize,
    ) -> Result<Vec<String>, Report> {
        let Some(query) = NamedPeopleQuery::new(name).filter(NamedPeopleQuery::names_anyone) else {
            return Ok(Vec::new());
        };
        let Some(limit) = PeopleSearchLimit::new(u32::try_from(limit).unwrap_or(u32::MAX)) else {
            return Ok(Vec::new());
        };
        let people = self.0.people_named(viewer, &query, limit).await?;
        let mut ids: Vec<String> = Vec::with_capacity(people.len());
        for person in people {
            let id = person.contact.user_id.as_ref().to_lowercase();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(ids)
    }
}
