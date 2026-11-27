//! The [`ColumnDefinitionStore`] port over the properties domain: a column's
//! definition is a `property_definitions` row owned by its database.

include!("pg_definition_store_body.rs");

#[cfg(test)]
mod test;
