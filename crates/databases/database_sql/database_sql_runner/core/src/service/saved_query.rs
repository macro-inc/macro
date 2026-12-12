//! Running a saved question by id, as one person, over its own database
//! alone, for an answer that can be stored and shown to people who cannot
//! open the database themselves.

use databases_core::models::QueryId;
use entity_access_core::models::ViewAccessLevel;
use tracing::field::Empty;

use super::*;
use crate::outcome::SavedQueryResult;

impl<Databases, Access, Soup, Contacts> DatabasesSql<Databases, Access, Soup, Contacts>
where
    Databases: DatabasesService,
    Access: EntityAccessService,
    Soup: SoupService,
    Contacts: ContactsService,
{
    /// Run the saved question `query_id` as `viewer`. Its catalog holds the
    /// question's own database and nothing else, not even the viewer's
    /// people, and access is capped at view, so the answer reads only that
    /// database and nothing is written. The viewer must be able to read the
    /// question and view its database now.
    #[tracing::instrument(
        name = "database.run_saved_query",
        skip_all,
        fields(query_id = %query_id, database_id = Empty, row_count = Empty, truncated = Empty)
    )]
    pub async fn run_saved_query(
        &self,
        viewer: Viewer,
        query_id: QueryId,
    ) -> Result<SavedQueryResult, SqlError> {
        let saved = self
            .databases
            .get_query(viewer.clone(), query_id)
            .await
            .map_err(|error| match error {
                SavedQueryError::NotFound => SqlError::NotFound,
                SavedQueryError::TooLong => SqlError::TooLong,
                SavedQueryError::Repo(report) => SqlError::Infrastructure(report),
            })?;
        // A question saved without a database, or whose database was
        // deleted, has nothing to run over.
        let database_id = saved.database_id.ok_or(SqlError::NotFound)?;
        tracing::Span::current().record("database_id", tracing::field::display(database_id));

        let capped = ViewOnlyAccess((*self.entity_access).clone());
        let receipt = database_receipt::<ViewAccessLevel, _>(&capped, &viewer, database_id)
            .await
            .map_err(|error| match error {
                AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_)
                | AccessError::NotFound(_) => SqlError::NotFound,
                other => SqlError::Infrastructure(rootcause::Report::new(other).into_dynamic()),
            })?;
        let detail = self
            .databases
            .get_database(receipt)
            .await
            .map_err(|error| match error {
                DatabaseError::Repo(report) => SqlError::Infrastructure(report),
                DatabaseError::NotFound | DatabaseError::Unauthorized => SqlError::NotFound,
                other => SqlError::Infrastructure(rootcause::Report::new(other).into_dynamic()),
            })?;
        let catalog = ViewerCatalog::of_database(detail);

        let sql = saved.definition.sql();
        let query = database_sql_engine::compile(catalog.catalog(), sql)?;
        if !matches!(query, Query::Select(_)) {
            return Err(SqlError::SavedQueryNotSelect);
        }
        let source = SoupRowSource {
            soup: self.soup.as_ref(),
            contacts: self.contacts.as_ref(),
            viewer: &viewer.user_id,
            catalog: catalog.catalog(),
            // Saved query outputs may be stored and shown to others who lack
            // access to the runner's referenced entities.
            entity_property_hydrator: None,
        };
        let sink = ReceiptOpsSink {
            databases: self.databases.as_ref(),
            receipt: None,
            viewer: &viewer,
            base_versions: &HashMap::new(),
            versions: Mutex::new(HashMap::new()),
        };
        let outcome = database_sql_engine::run(catalog.catalog(), sql, &source, &sink)
            .await
            .map_err(|failure| run_failure(failure, None))?;
        let shaped = shape(&catalog, &query, &outcome, HashMap::new())?;

        let answer = SavedQueryResult::from(shaped);
        let span = tracing::Span::current();
        span.record("row_count", answer.row_count);
        span.record("truncated", answer.truncated);
        Ok(answer)
    }
}
