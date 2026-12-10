//! Company logo imports reuse the image proxy's SSRF-safe fetch path.

use crm_core::{
    company_logo::{CompanyLogoFile, CompanyLogoImages, company_logo_content_type},
    model::CrmError,
};
use static_file_service_client::StaticFileServiceClient;
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;

const MAX_LOGO_BYTES: usize = 2 * 1024 * 1024;
const LOGO_IMAGE_HOST: &str = "The logo image host";
const INTERNAL_API_KEY_HEADER: &str = "x-internal-auth-key";
const INTERNAL_MACRO_USER_ID_HEADER: &str = "x-internal-macro-user-id";
/// Short server-side retries for an eventually-consistent DynamoDB metadata miss
/// right after a caller reserves and uploads a static image.
const METADATA_RETRY_DELAYS: [std::time::Duration; 2] = [
    std::time::Duration::from_millis(50),
    std::time::Duration::from_millis(150),
];

async fn validate_logo_image_bytes(
    bytes: bytes::Bytes,
    expected_type: &str,
) -> Result<(), CrmError> {
    if bytes.is_empty() {
        return Err(CrmError::InvalidRequest("logo image is empty".into()));
    }
    if bytes.len() > MAX_LOGO_BYTES {
        return Err(CrmError::InvalidRequest(
            "logo images must be at most 2 MiB".into(),
        ));
    }
    let expected_type = expected_type.to_owned();
    tokio::task::spawn_blocking(move || {
        let format = image::guess_format(&bytes)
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
        let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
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
    .map_err(|error| CrmError::StorageLayerError(error.into()))?
}

/// Static image storage, with public images fetched only through the image proxy.
pub struct StaticCompanyLogoImages {
    files: StaticFileServiceClient,
    proxy_url: String,
    internal_api_key: reqwest::header::HeaderValue,
    client: reqwest::Client,
}

impl std::fmt::Debug for StaticCompanyLogoImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StaticCompanyLogoImages")
            .finish_non_exhaustive()
    }
}

impl StaticCompanyLogoImages {
    /// Compose an existing static-file client and the configured image proxy,
    /// which takes the internal API key on behalf of the importing user.
    pub fn new(
        files: StaticFileServiceClient,
        image_proxy_url: &str,
        internal_api_key: &str,
    ) -> anyhow::Result<Self> {
        let mut internal_api_key = reqwest::header::HeaderValue::from_str(internal_api_key)?;
        internal_api_key.set_sensitive(true);
        Ok(Self {
            files,
            proxy_url: format!("{}/proxy", image_proxy_url.trim_end_matches('/')),
            internal_api_key,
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
        let id_str = id.to_string();
        for delay in METADATA_RETRY_DELAYS
            .into_iter()
            .map(Some)
            .chain(std::iter::once(None))
        {
            if let Some(file) = self.files.get_file_metadata(&id_str).await? {
                return Ok(Some(CompanyLogoFile {
                    owner_id: file.owner_id,
                    content_type: file.content_type,
                }));
            }
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
        }
        Ok(None)
    }

    #[tracing::instrument(name = "crm.logo.copy_upload", skip_all, fields(file_id = %id), err)]
    async fn copy_uploaded_image(
        &self,
        owner: &str,
        id: Uuid,
        content_type: &str,
    ) -> Result<Uuid, CrmError> {
        let normalized_type = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !company_logo_content_type(&normalized_type) {
            return Err(CrmError::InvalidRequest(
                "use a PNG, JPEG, GIF or WebP logo".into(),
            ));
        }
        let bytes = self
            .files
            .read_file_bounded(&id.to_string(), MAX_LOGO_BYTES)
            .await
            .map_err(|error| {
                let message = error.to_string();
                if message.contains("file is larger than") {
                    CrmError::InvalidRequest("logo images must be at most 2 MiB".into())
                } else if message.contains("File not found:") {
                    CrmError::InvalidRequest("logo image is unavailable".into())
                } else {
                    CrmError::StorageLayerError(error)
                }
            })?;
        validate_logo_image_bytes(bytes.clone(), &normalized_type).await?;
        let stored = self
            .files
            .put_named_bytes_for_user(owner, "company-logo", bytes, &normalized_type)
            .await?;
        Uuid::parse_str(&stored.id).map_err(|error| CrmError::StorageLayerError(error.into()))
    }

    #[tracing::instrument(name = "crm.logo.import", skip_all, err)]
    async fn copy_public_image(&self, owner: &str, url: &str) -> Result<Uuid, CrmError> {
        // The image proxy guards DNS, redirects, private addresses and size.
        // Never send the source URL to the static client's unrestricted fetch method.
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(INTERNAL_API_KEY_HEADER, self.internal_api_key.clone());
        headers.insert(
            INTERNAL_MACRO_USER_ID_HEADER,
            reqwest::header::HeaderValue::from_str(owner)
                .map_err(|error| CrmError::StorageLayerError(error.into()))?,
        );
        macro_tower_layers::inject_trace_headers(&mut headers);
        let mut response = self
            .client
            .get(&self.proxy_url)
            .query(&[("url", url)])
            .headers(headers)
            .send()
            .await
            .map_err(|error| {
                CrmError::Upstream(UpstreamError {
                    service: LOGO_IMAGE_HOST,
                    failure: UpstreamFailure::from_transport(&error),
                })
            })?;
        if let Some(failure) = UpstreamFailure::from_status(response.status(), response.headers()) {
            return Err(CrmError::Upstream(UpstreamError {
                service: LOGO_IMAGE_HOST,
                failure,
            }));
        }
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "the image proxy refused the internal credential"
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
        if response
            .content_length()
            .is_some_and(|size| size > MAX_LOGO_BYTES as u64)
        {
            return Err(CrmError::InvalidRequest(
                "logo images must be at most 2 MiB".into(),
            ));
        }
        let mut bytes = bytes::BytesMut::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| {
            CrmError::Upstream(UpstreamError {
                service: LOGO_IMAGE_HOST,
                failure: UpstreamFailure::from_transport(&error),
            })
        })? {
            if bytes.len() + chunk.len() > MAX_LOGO_BYTES {
                return Err(CrmError::InvalidRequest(
                    "logo images must be at most 2 MiB".into(),
                ));
            }
            bytes.extend_from_slice(&chunk);
        }
        let bytes = bytes.freeze();
        validate_logo_image_bytes(bytes.clone(), &content_type).await?;
        let stored = self
            .files
            .put_named_bytes_for_user(owner, "company-logo", bytes, &content_type)
            .await?;
        Uuid::parse_str(&stored.id).map_err(|error| CrmError::StorageLayerError(error.into()))
    }
}
