//! Live Word documents rendered to PDF by the convert service, the same
//! LibreOffice conversion uploads get.

use anyhow::Context;
use aws_sdk_s3::primitives::ByteStream;
use shared_types::convert::ConvertRequest;

use documents_core::ports::WordPdfConverter;

/// How long one conversion may take; the convert service bounds its own
/// LibreOffice run below this.
const CONVERT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// The header internal callers present their key in.
const INTERNAL_API_KEY_HEADER: &str = "x-internal-auth-key";

/// [`WordPdfConverter`] over the convert service's synchronous
/// `POST /internal/convert`, which reads and writes the document storage
/// bucket: the `.docx` goes in as a temporary file, its PDF comes back as one.
pub struct ConvertServiceWordPdf {
    s3: aws_sdk_s3::Client,
    bucket: String,
    http: reqwest::Client,
    convert_service_url: String,
    internal_auth_key: String,
}

impl ConvertServiceWordPdf {
    /// Convert through `convert_service_url`, staging files in `bucket`.
    pub fn new(
        s3: aws_sdk_s3::Client,
        bucket: String,
        convert_service_url: String,
        internal_auth_key: String,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            s3,
            bucket,
            http: reqwest::Client::builder()
                .timeout(CONVERT_TIMEOUT)
                .build()?,
            convert_service_url,
            internal_auth_key,
        })
    }

    #[tracing::instrument(name = "docx.convert_pdf", skip(self, docx), fields(docx_bytes = docx.len()), err)]
    async fn convert_docx(&self, document_id: &str, docx: Vec<u8>) -> anyhow::Result<Vec<u8>> {
        // Two-segment temporary files: storage event consumers treat them
        // as exports, and the bucket expires them after a day.
        let stem = format!(
            "temp_files/{document_id}-live-{}",
            macro_uuid::generate_uuid_v7()
        );
        let from_key = format!("{stem}.docx");
        let to_key = format!("{stem}.pdf");
        self.s3
            .put_object()
            .bucket(&self.bucket)
            .key(&from_key)
            .body(ByteStream::from(docx))
            .send()
            .await
            .context("staging the live .docx")?;

        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        self.http
            .post(format!("{}/internal/convert", self.convert_service_url))
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_auth_key)
            .json(&ConvertRequest {
                from_bucket: self.bucket.clone(),
                to_bucket: self.bucket.clone(),
                from_key,
                to_key: to_key.clone(),
            })
            .send()
            .await
            .context("calling the convert service")?
            .error_for_status()
            .context("the convert service refused the conversion")?;

        let pdf = self
            .s3
            .get_object()
            .bucket(&self.bucket)
            .key(&to_key)
            .send()
            .await
            .context("reading the converted PDF")?
            .body
            .collect()
            .await
            .context("reading the converted PDF")?
            .into_bytes()
            .to_vec();
        Ok(pdf)
    }
}

impl WordPdfConverter for ConvertServiceWordPdf {
    fn convert<'a>(
        &'a self,
        document_id: &'a str,
        docx: Vec<u8>,
    ) -> std::pin::Pin<Box<dyn Future<Output = anyhow::Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(self.convert_docx(document_id, docx))
    }
}
