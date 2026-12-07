use crate::constants::MACRO_INTERNAL_USER_ID_HEADER_KEY;

use super::DocumentStorageServiceClient;
use anyhow::Result;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use shared_types::document::response::{
    CreateDocumentRequest, CreateDocumentResponse, EMAIL_ATTACHMENT_NOT_FOUND_CODE,
};
use shared_types::document::{
    DocumentBasic, FileType,
    response::{LocationResponseData, LocationResponseV3},
};

#[cfg(test)]
mod test;

#[derive(Serialize, Deserialize)]
pub struct GetDocumentTextResponse {
    pub text: String,
}

/// How long someone opening a file waits for its copy to be marked ready
/// before the upload finalizer is left to do it.
const UPLOAD_READY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Serialize)]
struct ContentUploadedRequest {
    file_type: FileType,
    document_version_id: Option<String>,
}

impl DocumentStorageServiceClient {
    #[tracing::instrument(skip(self), err)]
    pub async fn publish_document_content_uploaded(
        &self,
        document_id: &str,
        file_type: FileType,
        document_version_id: Option<String>,
    ) -> Result<()> {
        let response = self
            .client
            .post(format!(
                "{}/internal/documents/{}/content-uploaded",
                self.url, document_id
            ))
            .json(&ContentUploadedRequest {
                file_type,
                document_version_id,
            })
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            let body = response
                .text()
                .await
                .unwrap_or_else(|_| "<failed to read body>".to_string());
            anyhow::bail!(
                "publishing document content upload failed: {} - {}",
                status,
                body
            );
        }

        Ok(())
    }

    /// Asks document storage to mark a document ready right after its bytes
    /// were uploaded, instead of waiting for the upload finalizer. False when
    /// document storage doesn't hold the bytes yet (409), which leaves the
    /// document pending for the finalizer, as before. Types that need more
    /// than their bytes are left to the finalizer and also answer true.
    #[tracing::instrument(name = "dss.mark_document_upload_ready", skip(self), err)]
    pub async fn mark_document_upload_ready(&self, document_id: &str) -> Result<bool> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(format!(
                "{}/internal/documents/{}/upload-ready",
                self.url, document_id
            ))
            .headers(headers)
            .timeout(UPLOAD_READY_TIMEOUT)
            .send()
            .await?;

        match response.status() {
            status if status.is_success() => Ok(true),
            StatusCode::CONFLICT => Ok(false),
            status => anyhow::bail!("marking an uploaded document ready failed: {status}"),
        }
    }

    pub async fn get_document_basic(&self, document_id: &str) -> Result<Option<DocumentBasic>> {
        let res = self
            .client
            .get(format!(
                "{}/internal/documents/{}/basic",
                self.url, document_id
            ))
            .send()
            .await?;

        let status_code = res.status();

        if status_code == StatusCode::NOT_FOUND {
            return Ok(None);
        }

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            tracing::error!(
                body=%body,
                status=%status_code,
                "unexpected response from document storage service"
            );
            anyhow::bail!("HTTP {}: {}", status_code, body);
        }

        let doc_data: DocumentBasic = res.json().await?;
        Ok(Some(doc_data))
    }

    pub async fn get_document_location(
        &self,
        document_id: String,
        document_version_id: String,
    ) -> Result<LocationResponseData> {
        let res = self
            .client
            .get(format!(
                "{}/internal/documents/{}/location?document_version_id={}",
                self.url, document_id, document_version_id,
            ))
            .send()
            .await?;

        let location_data = res.json::<LocationResponseData>().await?;
        Ok(location_data)
    }

    /// Get the document lcoation url ignoring version
    pub async fn get_recent_document_location(
        &self,
        document_id: String,
    ) -> Result<LocationResponseData> {
        let res = self
            .client
            .get(format!(
                "{}/internal/documents/{}/location",
                self.url, document_id,
            ))
            .send()
            .await?;

        let location_data = res.json::<LocationResponseData>().await?;
        Ok(location_data)
    }

    // === JWT-authenticated external API methods ===

    /// Get document basic info using JWT authentication (calls external API)
    #[tracing::instrument(skip(self, jwt_token))]
    pub async fn get_document_basic_external(
        &self,
        document_id: &str,
        jwt_token: &str,
    ) -> Result<Option<DocumentBasic>> {
        let res = self
            .external_request(
                reqwest::Method::GET,
                &format!("/documents/{}/basic", document_id),
                jwt_token,
            )
            .send()
            .await?;

        let status_code = res.status();

        if status_code == StatusCode::NOT_FOUND {
            return Ok(None);
        }

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            tracing::error!(
                body=%body,
                status=%status_code,
                "unexpected response from document storage service"
            );
            anyhow::bail!("HTTP {}: {}", status_code, body);
        }

        let doc_data: DocumentBasic = res.json().await?;
        Ok(Some(doc_data))
    }

    /// Get document location using JWT authentication (calls external API)
    #[tracing::instrument(skip(self, jwt_token))]
    pub async fn get_recent_document_location_v3_external(
        &self,
        document_id: &str,
        jwt_token: &str,
    ) -> Result<LocationResponseV3> {
        let res = self
            .external_request(
                reqwest::Method::GET,
                &format!("/documents/{}/location_v3", document_id),
                jwt_token,
            )
            .send()
            .await?;

        let status_code = res.status();

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            tracing::error!(
                body=%body,
                status=%status_code,
                document_id=%document_id,
                "external API error when fetching document location"
            );
            anyhow::bail!("HTTP {}: {}", status_code, body);
        }

        let location_data = res.json::<LocationResponseV3>().await?;
        Ok(location_data)
    }

    /// Get document text using JWT authentication (calls external API)
    #[tracing::instrument(skip(self, jwt_token))]
    pub async fn get_document_text_external(
        &self,
        document_id: &str,
        jwt_token: &str,
    ) -> Result<String> {
        let res = self
            .external_request(
                reqwest::Method::GET,
                &format!("/documents/{}/text", document_id),
                jwt_token,
            )
            .send()
            .await?;

        let status_code = res.status();

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            tracing::error!(
                body=%body,
                status=%status_code,
                document_id=%document_id,
                "external API error when fetching document text"
            );
            anyhow::bail!("HTTP {}: {}", status_code, body);
        }

        let response_data = res.json::<GetDocumentTextResponse>().await?;
        Ok(response_data.text)
    }

    /// Create a document
    #[tracing::instrument(skip(self, jwt_token))]
    pub async fn create_document_external(
        &self,
        req: CreateDocumentRequest,
        jwt_token: &str,
    ) -> Result<CreateDocumentResponse> {
        let res = self
            .external_request(reqwest::Method::POST, "/documents", jwt_token)
            .json(&req)
            .send()
            .await?;

        let status_code = res.status();

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            tracing::error!(
                body=%body,
                status=%status_code,
                document_name=%req.document_name,
                "external API error when creating document"
            );
            anyhow::bail!("HTTP {}: {}", status_code, body);
        }

        let response_data = res.json::<CreateDocumentResponse>().await?;
        Ok(response_data)
    }

    /// Create a document
    #[tracing::instrument(skip(self))]
    pub async fn create_document_internal(
        &self,
        req: CreateDocumentRequest,
        user_id: &str,
    ) -> Result<CreateDocumentResponse, CreateDocumentInternalError> {
        let url = format!("{}/internal/documents", self.url);

        let res = self
            .client
            .post(&url)
            .json(&req)
            .header(MACRO_INTERNAL_USER_ID_HEADER_KEY, user_id)
            .send()
            .await
            .map_err(CreateDocumentInternalError::internal)?;

        let status_code = res.status();

        if !status_code.is_success() {
            let body = res.text().await.unwrap_or("no body".to_string());
            if status_code == StatusCode::NOT_FOUND
                && serde_json::from_str::<ErrorCodeBody>(&body)
                    .is_ok_and(|body| body.code == EMAIL_ATTACHMENT_NOT_FOUND_CODE)
            {
                return Err(CreateDocumentInternalError::EmailAttachmentNotFound);
            }
            tracing::error!(
                body=%body,
                status=%status_code,
                document_name=%req.document_name,
                "external API error when creating document"
            );
            return Err(CreateDocumentInternalError::Internal(
                rootcause::report!("HTTP {status_code}: {body}").into_dynamic(),
            ));
        }

        res.json::<CreateDocumentResponse>()
            .await
            .map_err(CreateDocumentInternalError::internal)
    }
}

/// Why [`DocumentStorageServiceClient::create_document_internal`] failed.
#[derive(thiserror::Error, Debug)]
pub enum CreateDocumentInternalError {
    /// The request's `email_attachment_id` no longer exists, so there is
    /// nothing to import. Retrying cannot succeed.
    #[error("email attachment not found")]
    EmailAttachmentNotFound,
    /// The request failed or DSS answered with any other error.
    #[error("{0}")]
    Internal(rootcause::Report),
}

impl CreateDocumentInternalError {
    fn internal(error: reqwest::Error) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

#[derive(Deserialize)]
struct ErrorCodeBody {
    code: String,
}
