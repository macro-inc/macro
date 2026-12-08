//! Sync-service implementation of the collaborative document storage port.

use shared_types::sync_service::SyncServiceVersionID;
use sync_service_client::SyncServiceClient;

use documents_core::ports::sync::DocumentSyncPort;

/// A Loro snapshot containing only `spreadsheetMeta.formatVersion = 1`.
const SPREADSHEET_GOLDEN_SNAPSHOT: &[u8] =
    include_bytes!("../../../../../static_assets/spreadsheet-golden.1.bin");

impl DocumentSyncPort for crate::clients::SyncServiceDocuments {
    async fn delete_document(&self, document_id: &str) -> anyhow::Result<()> {
        SyncServiceClient::delete(self, document_id).await
    }

    async fn initialize_spreadsheet(&self, document_id: &str) -> anyhow::Result<()> {
        self.initialize_from_snapshot(document_id, SPREADSHEET_GOLDEN_SNAPSHOT)
            .await
    }

    async fn initialize_canvas(&self, document_id: &str) -> anyhow::Result<()> {
        self.initialize_from_snapshot(
            document_id,
            include_bytes!("../../../../../static_assets/canvas-golden.1.bin"),
        )
        .await
    }

    async fn exists(&self, document_id: &str) -> anyhow::Result<bool> {
        SyncServiceClient::exists(self, document_id).await
    }

    async fn current_state(&self, document_id: &str) -> anyhow::Result<Option<Vec<u8>>> {
        Ok(SyncServiceClient::current_state(self, document_id)
            .await?
            .map(|state| state.snapshot))
    }

    async fn copy_document(
        &self,
        original_document_id: &str,
        target_document_id: &str,
        version_id: Option<SyncServiceVersionID>,
    ) -> anyhow::Result<()> {
        SyncServiceClient::copy_document(self, original_document_id, target_document_id, version_id)
            .await
    }
}
