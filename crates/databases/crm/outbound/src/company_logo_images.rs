//! Company logo imports reuse the unfurl proxy's SSRF-safe fetch path.

use crm_core::{
    company_logo::{CompanyLogoFile, CompanyLogoImages, company_logo_content_type},
    model::CrmError,
};
use static_file_service_client::StaticFileServiceClient;
use uuid::Uuid;

/// Static image storage, with public images fetched only through the unfurl service.
pub struct StaticCompanyLogoImages {
    files: StaticFileServiceClient,
    proxy_url: String,
    client: reqwest::Client,
}

impl std::fmt::Debug for StaticCompanyLogoImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaticCompanyLogoImages")
            .finish_non_exhaustive()
    }
}

impl StaticCompanyLogoImages {
    /// Compose an existing static-file client and the configured unfurl endpoint.
    pub fn new(files: StaticFileServiceClient, unfurl_url: &str) -> anyhow::Result<Self> {
        Ok(Self {
            files,
            proxy_url: format!("{}/proxy", unfurl_url.trim_end_matches('/')),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(15))
                .build()?,
        })
    }
}

#[async_trait::async_trait]
impl CompanyLogoImages for StaticCompanyLogoImages {
    #[tracing::instrument(name = "crm.logo.metadata", skip_all, fields(file_id = %id), err)]
    async fn file(&self, id: Uuid) -> Result<Option<CompanyLogoFile>, CrmError> {
        Ok(self
            .files
            .get_file_metadata(&id.to_string())
            .await?
            .map(|file| CompanyLogoFile {
                owner_id: file.owner_id,
                content_type: file.content_type,
                uploaded: file.is_uploaded,
            }))
    }

    #[tracing::instrument(name = "crm.logo.import", skip_all, err)]
    async fn copy_public_image(&self, owner: &str, url: &str) -> Result<Uuid, CrmError> {
        // The unfurl service guards DNS, redirects, private addresses and size.
        // Never send the source URL to the static client's unrestricted fetch method.
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let mut response = self
            .client
            .get(&self.proxy_url)
            .query(&[("url", url)])
            .headers(headers)
            .send()
            .await
            .map_err(reqwest::Error::without_url)
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        if response.status().is_server_error()
            || response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "logo image fetch is temporarily unavailable"
            )));
        }
        if !response.status().is_success() {
            return Err(CrmError::InvalidRequest(
                "could not fetch the public logo image".into(),
            ));
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !company_logo_content_type(&content_type) {
            return Err(CrmError::InvalidRequest(
                "use a PNG, JPEG, GIF or WebP logo".into(),
            ));
        }
        const MAX_BYTES: usize = 2 * 1024 * 1024;
        if response
            .content_length()
            .is_some_and(|size| size > MAX_BYTES as u64)
        {
            return Err(CrmError::InvalidRequest(
                "logo images must be at most 2 MiB".into(),
            ));
        }
        let mut bytes = bytes::BytesMut::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(reqwest::Error::without_url)
            .map_err(|error| CrmError::StorageLayerError(error.into()))?
        {
            if bytes.len() + chunk.len() > MAX_BYTES {
                return Err(CrmError::InvalidRequest(
                    "logo images must be at most 2 MiB".into(),
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err(CrmError::InvalidRequest("logo image is empty".into()));
        }
        let bytes = bytes.freeze();
        let image_bytes = bytes.clone();
        let expected_type = content_type.clone();
        tokio::task::spawn_blocking(move || {
            let format = image::guess_format(&image_bytes)
                .map_err(|_| CrmError::InvalidRequest("invalid logo image".into()))?;
            if !matches!(
                format,
                image::ImageFormat::Png
                    | image::ImageFormat::Jpeg
                    | image::ImageFormat::Gif
                    | image::ImageFormat::WebP
            ) || format.to_mime_type() != expected_type
            {
                return Err(CrmError::InvalidRequest("invalid logo image type".into()));
            }
            let mut reader =
                image::ImageReader::with_format(std::io::Cursor::new(image_bytes), format);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            reader
                .decode()
                .map_err(|_| CrmError::InvalidRequest("invalid or oversized logo image".into()))?;
            Ok::<_, CrmError>(())
        })
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))??;
        let stored = self
            .files
            .put_named_bytes_for_user(owner, "company-logo", bytes, &content_type)
            .await?;
        Uuid::parse_str(&stored.id).map_err(|error| CrmError::StorageLayerError(error.into()))
    }
}
