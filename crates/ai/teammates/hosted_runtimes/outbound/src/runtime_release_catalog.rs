//! [`RuntimeReleaseCatalog`] over the release records in the Nix cache
//! bucket, read with the AWS SDK, and [`BundleUrls`] presigning downloads of
//! the bundles beside them.

use aws_sdk_s3::Client;
use aws_sdk_s3::config::Region;
use aws_sdk_s3::presigning::PresigningConfig;
use semver::Version;
use tracing::field::Empty;

use hosted_runtimes_core::image_admin::{ImageFileUrls, image_file_key};
use hosted_runtimes_core::image_upgrade::{ImageFile, ImageVersion, SourceUrl};
use hosted_runtimes_core::ports::{BundleUrls, RuntimeReleaseCatalog};
use hosted_runtimes_core::runtime_release::{
    MAX_RECORD_BYTES, RELEASES_PREFIX, RuntimeCatalogError, RuntimeRelease, RuntimeReleaseError,
    read_release, release_key, released_versions,
};

/// The release records in one bucket.
#[derive(Clone)]
pub struct S3RuntimeReleaseCatalog {
    client: Client,
    bucket: String,
}

fn unavailable(error: impl std::error::Error + Send + Sync + 'static) -> RuntimeCatalogError {
    RuntimeCatalogError::Unavailable(Box::new(error))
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

impl S3RuntimeReleaseCatalog {
    /// Whether `key` exists, by a listing of it.
    async fn listed(&self, key: &str) -> Result<bool, RuntimeCatalogError> {
        let page = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(key)
            .max_keys(1)
            .send()
            .await
            .map_err(unavailable)?;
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
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(RELEASES_PREFIX)
            .into_paginator()
            .send();
        let mut keys = Vec::new();
        while let Some(page) = pages.next().await {
            let page = page.map_err(unavailable)?;
            keys.extend(
                page.contents()
                    .iter()
                    .filter_map(|object| object.key())
                    .map(str::to_owned),
            );
        }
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
        let span = tracing::Span::current();
        let object = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(release_key(version))
            .send()
            .await
        {
            Ok(object) => object,
            Err(error) if error.as_service_error().is_some_and(|e| e.is_no_such_key()) => {
                span.record("found", false);
                return Ok(None);
            }
            // Listing is granted on the runtime's prefix only, so S3 says
            // 403 for a missing key: missing if a listing of it is empty.
            Err(error)
                if error.as_service_error().and_then(|e| e.meta().code())
                    == Some("AccessDenied")
                    && !self.listed(&release_key(version)).await? =>
            {
                span.record("found", false);
                return Ok(None);
            }
            Err(error) => return Err(unavailable(error)),
        };
        span.record("found", true);
        let declared = object
            .content_length()
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or(0);
        if declared > MAX_RECORD_BYTES {
            return Err(RuntimeCatalogError::Malformed {
                version: version.clone(),
                source: Box::new(RuntimeReleaseError::TooLarge(declared)),
            });
        }
        // Read at most one byte past the limit, whatever the length header
        // said.
        let mut body = object.body;
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk.map_err(unavailable)?);
            if bytes.len() > MAX_RECORD_BYTES {
                return Err(RuntimeCatalogError::Malformed {
                    version: version.clone(),
                    source: Box::new(RuntimeReleaseError::TooLarge(bytes.len())),
                });
            }
        }
        span.record("bytes", bytes.len());
        read_release(version, &bytes).map(Some)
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
        let config = PresigningConfig::expires_in(lifetime).map_err(unavailable)?;
        let request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(release.bundle_key())
            .presigned(config)
            .await
            .map_err(unavailable)?;
        Ok(request.uri().to_owned())
    }
}

/// The image bucket is this bucket: the image workflow uploads each
/// release's files beside the runtime bundles.
impl ImageFileUrls for S3RuntimeReleaseCatalog {
    type Err = RuntimeCatalogError;

    /// Presigned locally: no request reaches S3 until a host downloads.
    #[tracing::instrument(
        name = "computer.image_release.file_url",
        skip_all,
        fields(image = %version, file = %file.name),
        err
    )]
    async fn file_url(
        &self,
        version: &ImageVersion,
        file: &ImageFile,
        lifetime: std::time::Duration,
    ) -> Result<SourceUrl, RuntimeCatalogError> {
        let config = PresigningConfig::expires_in(lifetime).map_err(unavailable)?;
        let request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(image_file_key(version, file))
            .presigned(config)
            .await
            .map_err(unavailable)?;
        SourceUrl::try_new(request.uri()).ok_or_else(|| {
            RuntimeCatalogError::Unavailable("the presigned image URL is not https".into())
        })
    }
}

#[cfg(test)]
mod test;
