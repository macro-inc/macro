use aws_sdk_s3::{self as s3, primitives::ByteStream};

#[tracing::instrument(skip(client))]
pub(in crate::service::s3) async fn upload_document(
    client: &s3::Client,
    bucket: &str,
    key: &str,
    byte_stream: ByteStream,
    content_type: Option<&str>,
) -> anyhow::Result<()> {
    if cfg!(feature = "local") {
        return Ok(());
    }

    let mut req = client
        .put_object()
        .bucket(bucket)
        .key(key)
        .body(byte_stream);
    if let Some(ct) = content_type {
        req = req.content_type(ct);
    }
    req.send().await?;

    Ok(())
}
