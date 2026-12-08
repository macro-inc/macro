//! [`ReleaseBucket`] over the runtime bucket with CI's key: it reads and
//! creates keys under `agent-runtime-bundles/` and can't list them, so S3 answers
//! a missing key with 403 as often as 404, and both mean missing. Creates
//! are conditional (`If-None-Match: *`): a key is written once.

use std::io::Read;
use std::path::Path;

use aws_sdk_s3::Client;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_s3::operation::get_object::GetObjectOutput;
use aws_sdk_s3::primitives::ByteStream;
use semver::Version;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tracing::field::Empty;

use hosted_runtimes_core::runtime_publish::{
    BucketError, Created, ObjectBody, PinnedContract, ReleaseBucket, Sha256Hex, SourceSha,
    bundle_key, contract_key, read_published,
};
use hosted_runtimes_core::runtime_release::{
    MAX_RECORD_BYTES, RuntimeRelease, RuntimeReleaseError, release_key,
};

/// The runtime bucket, as the release workflow writes it.
#[derive(Clone)]
pub struct S3ReleaseBucket {
    client: Client,
    bucket: String,
}

/// Local test credentials cannot be used to publish a release.
#[derive(Debug, thiserror::Error)]
#[error("LOCAL_AWS_URL is incompatible with the release catalog")]
pub struct LocalAwsReleaseConfig;

impl S3ReleaseBucket {
    /// `bucket` at the validated regional S3 endpoint, with the process's
    /// AWS credentials. The endpoint takes precedence over SDK overrides.
    /// LocalStack configuration is incompatible with this release client.
    pub async fn new(
        bucket: impl Into<String>,
        region: impl Into<String>,
        endpoint: impl Into<String>,
    ) -> Result<Self, LocalAwsReleaseConfig> {
        if macro_aws_config::is_local_aws() {
            return Err(LocalAwsReleaseConfig);
        }

        let config = macro_aws_config::get_macro_aws_config().await;
        let s3 = aws_sdk_s3::config::Builder::from(&config)
            .region(Region::new(region.into()))
            .endpoint_url(endpoint)
            .build();
        Ok(Self::from_client(Client::from_conf(s3), bucket))
    }

    /// `bucket`, reached with `client`.
    pub fn from_client(client: Client, bucket: impl Into<String>) -> Self {
        Self {
            client,
            bucket: bucket.into(),
        }
    }

    /// The object at `key`, or `None` when it is missing (404, or 403 for
    /// a key the bucket won't confirm).
    async fn get(&self, key: &str) -> Result<Option<GetObjectOutput>, BucketError> {
        match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(object) => Ok(Some(object)),
            Err(error) if missing(&error) => Ok(None),
            Err(error) => Err(unavailable(key, error)),
        }
    }

    /// The bytes at `key`, at most `limit` of them.
    async fn small(&self, key: &str, limit: usize) -> Result<Option<Vec<u8>>, BucketError> {
        let Some(object) = self.get(key).await? else {
            return Ok(None);
        };
        let mut body = object.body;
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk.map_err(|error| unavailable(key, error))?);
            if bytes.len() > limit {
                return Err(unavailable(key, RuntimeReleaseError::TooLarge(bytes.len())));
            }
        }
        Ok(Some(bytes))
    }
}

fn unavailable(key: &str, error: impl std::error::Error + Send + Sync + 'static) -> BucketError {
    BucketError::Unavailable {
        key: key.to_owned(),
        source: Box::new(error),
    }
}

/// S3 says the key is missing: without the list permission, 403 too.
fn missing<E: ProvideErrorMetadata, R>(error: &SdkError<E, R>) -> bool {
    matches!(
        error.code(),
        Some("NoSuchKey" | "NotFound" | "AccessDenied" | "Forbidden")
    )
}

/// The key exists: the conditional create was refused.
fn exists<E: ProvideErrorMetadata, R>(error: &SdkError<E, R>) -> bool {
    matches!(error.code(), Some("PreconditionFailed"))
}

impl ReleaseBucket for S3ReleaseBucket {
    #[tracing::instrument(name = "teammate_runtime.bucket.release", skip_all, fields(%version, found = Empty), err)]
    async fn release(&self, version: &Version) -> Result<Option<RuntimeRelease>, BucketError> {
        let found = self.small(&release_key(version), MAX_RECORD_BYTES).await?;
        tracing::Span::current().record("found", found.is_some());
        Ok(found
            .map(|bytes| read_published(version, &bytes))
            .transpose()?)
    }

    #[tracing::instrument(name = "teammate_runtime.bucket.contract", skip_all, fields(major, found = Empty), err)]
    async fn contract(&self, major: u64) -> Result<Option<PinnedContract>, BucketError> {
        let key = contract_key(major);
        let found = self.small(&key, MAX_RECORD_BYTES).await?;
        tracing::Span::current().record("found", found.is_some());
        found
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|error| unavailable(&key, error)))
            .transpose()
    }

    #[tracing::instrument(name = "teammate_runtime.bucket.create", skip_all, fields(%key, created = Empty), err)]
    async fn create(&self, key: &str, body: ObjectBody) -> Result<Created, BucketError> {
        let body = match body {
            ObjectBody::Bytes(bytes) => ByteStream::from(bytes),
            ObjectBody::File(path) => ByteStream::from_path(&path)
                .await
                .map_err(|error| unavailable(key, error))?,
        };
        let created = match self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .if_none_match("*")
            .body(body)
            .send()
            .await
        {
            Ok(_) => Created::Created,
            Err(error) if exists(&error) => Created::Exists,
            Err(error) => return Err(unavailable(key, error)),
        };
        tracing::Span::current().record("created", created == Created::Created);
        Ok(created)
    }

    #[tracing::instrument(name = "teammate_runtime.bucket.digest", skip_all, fields(%key, found = Empty), err)]
    async fn digest(&self, key: &str) -> Result<Option<Sha256Hex>, BucketError> {
        let Some(object) = self.get(key).await? else {
            tracing::Span::current().record("found", false);
            return Ok(None);
        };
        tracing::Span::current().record("found", true);
        let mut hasher = Sha256::new();
        let mut body = object.body;
        while let Some(chunk) = body.next().await {
            hasher.update(chunk.map_err(|error| unavailable(key, error))?);
        }
        Sha256Hex::try_from(hex::encode(hasher.finalize()))
            .map(Some)
            .map_err(|error| unavailable(key, error))
    }

    async fn read(&self, key: &str) -> Result<Option<Vec<u8>>, BucketError> {
        self.small(key, MAX_RECORD_BYTES).await
    }

    #[tracing::instrument(name = "teammate_runtime.bucket.same_archive", skip_all, fields(%source, same = Empty), err)]
    async fn same_archive(&self, source: &SourceSha, tar: &Path) -> Result<bool, BucketError> {
        let key = bundle_key(source, "runtime.tar.zst");
        let object = self
            .get(&key)
            .await?
            .ok_or_else(|| unavailable(&key, std::io::Error::from(std::io::ErrorKind::NotFound)))?;
        // Down to a file, then compared off the async threads.
        let download = tempfile::NamedTempFile::new().map_err(|error| unavailable(&key, error))?;
        let mut file = tokio::fs::File::from_std(
            download
                .reopen()
                .map_err(|error| unavailable(&key, error))?,
        );
        let mut body = object.body;
        while let Some(chunk) = body.next().await {
            file.write_all(&chunk.map_err(|error| unavailable(&key, error))?)
                .await
                .map_err(|error| unavailable(&key, error))?;
        }
        file.flush()
            .await
            .map_err(|error| unavailable(&key, error))?;
        let tar = tar.to_owned();
        let compressed = download.path().to_owned();
        let same = tokio::task::spawn_blocking(move || same_bytes(&compressed, &tar))
            .await
            .map_err(|error| unavailable(&key, error))?
            .map_err(|error| unavailable(&key, error))?;
        drop(download);
        tracing::Span::current().record("same", same);
        Ok(same)
    }
}

/// Whether the zstd file `compressed` decompresses to the bytes of `plain`.
fn same_bytes(compressed: &Path, plain: &Path) -> std::io::Result<bool> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(std::fs::File::open(compressed)?)
        .map_err(std::io::Error::other)?;
    let mut left = std::io::BufReader::new(decoder);
    let mut right = std::io::BufReader::new(std::fs::File::open(plain)?);
    let (mut a, mut b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let read = read_full(&mut left, &mut a)?;
        if read != read_full(&mut right, &mut b)? || a[..read] != b[..read] {
            return Ok(false);
        }
        if read == 0 {
            return Ok(true);
        }
    }
}

/// Fill `buffer` as far as the reader goes.
fn read_full(reader: &mut impl Read, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod test;
