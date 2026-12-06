//! Which apps the catalog lists.

use connect_registry::{Access, App, ClientRegistration, Status};

/// The status the catalog lists when none is asked for.
pub const LISTED_BY_DEFAULT: Status = Status::Live;

/// What a catalog read narrows to. `None` in a field is any value; an app
/// another one supersedes is never listed.
#[derive(Clone, Copy, Debug, Default)]
pub struct CatalogFilter {
    /// Only apps with this status.
    pub status: Option<Status>,
    /// Only apps that serve this access.
    pub access: Option<Access>,
    /// Only apps whose OAuth client is registered this way.
    pub registration: Option<ClientRegistration>,
}

/// The apps `filter` lists, in registry order.
pub fn select<'a>(apps: &'a [App], filter: &'a CatalogFilter) -> impl Iterator<Item = &'a App> {
    apps.iter()
        .filter(|app| filter.status.is_none_or(|status| app.status == status))
        .filter(|app| app.superseded_by.is_none())
        .filter(|app| {
            filter
                .access
                .is_none_or(|access| app.access.contains(&access))
        })
        .filter(|app| {
            filter
                .registration
                .is_none_or(|kind| app.client_registration == kind)
        })
}

#[cfg(test)]
mod test;
