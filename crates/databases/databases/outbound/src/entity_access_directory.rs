//! Which databases a viewer can reach, asked of the owning `entity_access`
//! domain, whose source-id and highest-grant rules are not copied here.

include!("entity_access_directory_body.rs");

#[cfg(all(test, feature = "postgres"))]
mod test;
