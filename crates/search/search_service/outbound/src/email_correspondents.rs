//! Postgres and OpenSearch reads behind `from:` and `to:` correspondent
//! autocomplete in Mail search.

use std::sync::Arc;

use email_db_client::contacts::get::fetch_contact_names_by_link_ids_and_emails;
use email_links_core::ports::InboxDirectory;
use email_links_outbound::PgEmailLinks;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_client::OpensearchClient;
use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentAggregationResult,
};
use readonly_pool::ReadOnlyPool;
use rootcause::Report;
use search_service_core::access::SearchInbox;
use search_service_core::email_correspondents::{
    CorrespondentContactName, EmailCorrespondentSource,
};
use uuid::Uuid;

/// Reads readable inboxes and `email_contacts` display names from `db` and
/// correspondent buckets from `opensearch_client`.
pub struct EmailCorrespondentsPgSource {
    pub db: ReadOnlyPool,
    pub opensearch_client: Arc<OpensearchClient>,
}

impl EmailCorrespondentSource for EmailCorrespondentsPgSource {
    async fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<SearchInbox>, Report> {
        let links = PgEmailLinks::new((*self.db).clone())
            .search_inboxes(user.as_ref())
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        Ok(links
            .into_iter()
            .map(|link| SearchInbox {
                link_id: link.id,
                deleting: link.deleting,
            })
            .collect())
    }

    async fn correspondent_buckets(
        &self,
        args: EmailCorrespondentAggregationArgs,
    ) -> Result<EmailCorrespondentAggregationResult, Report> {
        self.opensearch_client
            .suggest_email_correspondents(&args, None)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))
    }

    async fn contact_names(
        &self,
        link_ids: &[Uuid],
        emails: &[String],
    ) -> Result<Vec<CorrespondentContactName>, Report> {
        let rows = fetch_contact_names_by_link_ids_and_emails(&self.db, link_ids, emails)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?;
        Ok(rows
            .into_iter()
            .map(|row| CorrespondentContactName {
                link_id: row.link_id,
                email: row.email,
                name: row.name,
            })
            .collect())
    }
}
