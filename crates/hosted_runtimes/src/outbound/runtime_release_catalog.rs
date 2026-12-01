//! [`RuntimeReleaseCatalog`] and [`ImageReleaseCatalog`] over the release
//! records in the Nix cache bucket, read with the AWS SDK, presigning
//! downloads of the bundles and image files beside them ([`BundleUrls`],
//! [`ImageReleaseCatalog::image_sources`]).

use aws_sdk_s3::Client;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::presigning::PresigningConfig;
use semver::Version;
use tracing::field::Empty;

use crate::domain::image_release::{
    IMAGE_RELEASES_PREFIX, ImageCatalogError, ImageRelease, ImageReleaseError, image_release_key,
    read_image_release, released_image_versions,
};
use crate::domain::image_upgrade::{ImageSource, SourceUrl};
use crate::domain::ports::{BundleUrls, ImageReleaseCatalog, RuntimeReleaseCatalog};
use crate::domain::runtime_release::{
    MAX_RECORD_BYTES, RELEASES_PREFIX, RuntimeCatalogError, RuntimeRelease, RuntimeReleaseError,
    read_release, release_key, released_versions,
};

/// The release records of both catalogs in one bucket.
#[derive(Clone)]
pub struct S3RuntimeReleaseCatalog {
    client: Client,
    bucket: String,
}

impl S3RuntimeReleaseCatalog {
    /// The catalog in `bucket`, in the AWS region `region`, with the
    /// process's AWS configuration (`macro_aws_config`).
    pub async fn new(bucket: impl Into<String>, region: impl Into<String>) -> Self {
        let config = macro_aws_config::get_macro_aws_config().await;
        let s3 = aws_sdk_s3::config::Builder::from(&config)
            .region(Region::new(region.into()))
            .force_path_style(macro_aws_config::is_local_aws())
            .build();
        Self::from_client(Client::from_conf(s3), bucket)
    }

    /// The catalog in `bucket`, read with `client`.
    pub fn from_client(client: Client, bucket: impl Into<String>) -> Self {
        Self {
            client,
            bucket: bucket.into(),
        }
    }
}

/// A record's bytes as read, before they are parsed.
enum Record {
    /// No object has the key.
    Missing,
    /// Larger than a record holds, by this many bytes read or declared.
    TooLarge(usize),
    /// The object's bytes.
    Bytes(Vec<u8>),
}

type ReadError = Box<dyn std::error::Error + Send + Sync + 'static>;

impl S3RuntimeReleaseCatalog {
    /// Read the record at `key`, at most [`MAX_RECORD_BYTES`]. Records the
    /// current span's `found` and `bytes`.
    async fn read_record(&self, key: &str) -> Result<Record, ReadError> {
        let span = tracing::Span::current();
        let object = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(object) => object,
            Err(error) if error.as_service_error().is_some_and(|e| e.is_no_such_key()) => {
                span.record("found", false);
                return Ok(Record::Missing);
            }
            // Listing is granted on the catalogs' prefixes only, so S3 says
            // 403 for a missing key: missing if a listing of it is empty.
            Err(error)
                if error.as_service_error().and_then(|e| e.meta().code())
                    == Some("AccessDenied")
                    && !self.listed(key).await? =>
            {
                span.record("found", false);
                return Ok(Record::Missing);
            }
            Err(error) => return Err(Box::new(error)),
        };
        span.record("found", true);
        let declared = object
            .content_length()
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or(0);
        if declared > MAX_RECORD_BYTES {
            return Ok(Record::TooLarge(declared));
        }
        // Read at most one byte past the limit, whatever the length header
        // said.
        let mut body = object.body;
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk?);
            if bytes.len() > MAX_RECORD_BYTES {
                return Ok(Record::TooLarge(bytes.len()));
            }
        }
        span.record("bytes", bytes.len());
        Ok(Record::Bytes(bytes))
    }

    /// Every key under `prefix`.
    async fn keys(&self, prefix: &str) -> Result<Vec<String>, ReadError> {
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(prefix)
            .into_paginator()
            .send();
        let mut keys = Vec::new();
        while let Some(page) = pages.next().await {
            let page = page?;
            keys.extend(
                page.contents()
                    .iter()
                    .filter_map(|object| object.key())
                    .map(str::to_owned),
            );
        }
        Ok(keys)
    }

    /// Whether `key` exists, by a listing of it.
    async fn listed(&self, key: &str) -> Result<bool, ReadError> {
        let page = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(key)
            .max_keys(1)
            .send()
            .await?;
        Ok(page
            .contents()
            .iter()
            .any(|object| object.key() == Some(key)))
    }
}

impl RuntimeReleaseCatalog for S3RuntimeReleaseCatalog {
    #[tracing::instrument(
        name = "teammate_runtime.catalog.list",
        skip_all,
        fields(objects = Empty, versions = Empty),
        err
    )]
    async fn list_versions(&self) -> Result<Vec<Version>, RuntimeCatalogError> {
        let keys = self
            .keys(RELEASES_PREFIX)
            .await
            .map_err(RuntimeCatalogError::Unavailable)?;
        let versions = released_versions(keys.iter().map(String::as_str));
        let span = tracing::Span::current();
        span.record("objects", keys.len());
        span.record("versions", versions.len());
        Ok(versions)
    }

    #[tracing::instrument(
        name = "teammate_runtime.catalog.get",
        skip_all,
        fields(%version, found = Empty, bytes = Empty),
        err
    )]
    async fn get(&self, version: &Version) -> Result<Option<RuntimeRelease>, RuntimeCatalogError> {
        match self
            .read_record(&release_key(version))
            .await
            .map_err(RuntimeCatalogError::Unavailable)?
        {
            Record::Missing => Ok(None),
            Record::TooLarge(bytes) => Err(RuntimeCatalogError::Malformed {
                version: version.clone(),
                source: Box::new(RuntimeReleaseError::TooLarge(bytes)),
            }),
            Record::Bytes(bytes) => read_release(version, &bytes).map(Some),
        }
    }
}

impl BundleUrls for S3RuntimeReleaseCatalog {
    /// Presigned locally: no request reaches S3 until the guest downloads.
    #[tracing::instrument(
        name = "teammate_runtime.bundle_url",
        skip_all,
        fields(version = %release.version()),
        err
    )]
    async fn bundle_url(
        &self,
        release: &RuntimeRelease,
        lifetime: std::time::Duration,
    ) -> Result<String, RuntimeCatalogError> {
        self.presign(&release.bundle_key(), lifetime)
            .await
            .map_err(RuntimeCatalogError::Unavailable)
    }
}

impl S3RuntimeReleaseCatalog {
    /// Presign a download of `key` for `lifetime`, locally: no request
    /// reaches S3 until it is used.
    async fn presign(
        &self,
        key: &str,
        lifetime: std::time::Duration,
    ) -> Result<String, ReadError> {
        let config = PresigningConfig::expires_in(lifetime)?;
        let request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .presigned(config)
            .await?;
        Ok(request.uri().to_owned())
    }
}

impl ImageReleaseCatalog for S3RuntimeReleaseCatalog {
    #[tracing::instrument(
        name = "computer.image_catalog.list",
        skip_all,
        fields(objects = Empty, versions = Empty),
        err
    )]
    async fn list_image_versions(&self) -> Result<Vec<Version>, ImageCatalogError> {
        let keys = self
            .keys(IMAGE_RELEASES_PREFIX)
            .await
            .map_err(ImageCatalogError::Unavailable)?;
        let versions = released_image_versions(keys.iter().map(String::as_str));
        let span = tracing::Span::current();
        span.record("objects", keys.len());
        span.record("versions", versions.len());
        Ok(versions)
    }

    #[tracing::instrument(
        name = "computer.image_catalog.get",
        skip_all,
        fields(%version, found = Empty, bytes = Empty),
        err
    )]
    async fn get_image(&self, version: &Version) -> Result<Option<ImageRelease>, ImageCatalogError> {
        match self
            .read_record(&image_release_key(version))
            .await
            .map_err(ImageCatalogError::Unavailable)?
        {
            Record::Missing => Ok(None),
            Record::TooLarge(bytes) => Err(ImageCatalogError::Malformed {
                version: version.clone(),
                source: Box::new(ImageReleaseError::TooLarge(bytes)),
            }),
            Record::Bytes(bytes) => read_image_release(version, &bytes).map(Some),
        }
    }

    #[tracing::instrument(
        name = "computer.image_catalog.sources",
        skip_all,
        fields(version = %release.version()),
        err
    )]
    async fn image_sources(
        &self,
        release: &ImageRelease,
        lifetime: std::time::Duration,
    ) -> Result<Vec<ImageSource>, ImageCatalogError> {
        let mut sources = Vec::new();
        for file in release.files().files() {
            let url = self
                .presign(&release.file_key(file), lifetime)
                .await
                .map_err(ImageCatalogError::Unavailable)?;
            let url = SourceUrl::try_new(&url).ok_or_else(|| {
                ImageCatalogError::Unavailable("a presigned image URL is not https".into())
            })?;
            sources.push(ImageSource {
                file: file.clone(),
                url,
            });
        }
        Ok(sources)
    }
}

#[cfg(test)]
mod test;
