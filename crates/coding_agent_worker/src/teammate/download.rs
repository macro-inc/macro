//! Downloading an image release's archive for the engine to load: the
//! zstd-compressed `docker save` archive the image catalog names, streamed
//! to `~/.macrod/teammates/images/`, its SHA-256 checked against the
//! release, then decompressed beside it. The presigned URL is a credential
//! until it expires: it is never logged.

use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_runtime_protocol::domain::schema::v0::TeammateImage;
use futures::StreamExt as _;
use sha2::{Digest as _, Sha256};
use tokio::io::AsyncWriteExt as _;

use super::engine::FetchError;

/// How long one download may take: a 1.5 GiB image on a slow home line.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// How long to wait for the download to start answering.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// The largest compressed archive macrod downloads: a release is about
/// 1.5 GiB.
pub const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// The largest decompressed archive macrod writes: the image is about
/// 4.5 GiB loaded.
pub const MAX_IMAGE_BYTES: u64 = 24 * 1024 * 1024 * 1024;

/// Where the archives are kept while they are fetched and loaded.
pub fn images_directory() -> Result<PathBuf, FetchError> {
    super::store::teammates_directory()
        .map(|directory| directory.join("images"))
        .map_err(|error| FetchError::Unavailable(error.to_string()))
}

/// Download `image`'s archive into `directory` and return the path of the
/// decompressed archive, ready to load. The compressed file is removed; the
/// caller removes the returned one after the load.
pub async fn download(image: &TeammateImage, directory: &Path) -> Result<PathBuf, FetchError> {
    let digest_ok = image.sha256.len() == 64
        && image
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !digest_ok {
        return Err(FetchError::Unavailable(
            "the release's digest is not 64 lowercase hex digits".to_owned(),
        ));
    }
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| FetchError::Unavailable(format!("images directory: {error}")))?;
    // Each download has files of its own: two installs of one release, or
    // two macrods sharing the directory, never write or remove each
    // other's. A guard removes them however the fetch ends, an aborted
    // supervisor included.
    let unique = format!(
        "{}-{}-{:016x}",
        image.sha256,
        std::process::id(),
        rand::random::<u64>()
    );
    let compressed = Removed(directory.join(format!("{unique}.tar.zst.partial")));
    let archive = Removed(directory.join(format!("{unique}.tar")));

    let digest = fetch_to(&image.url, &compressed.0).await?;
    if digest != image.sha256 {
        return Err(FetchError::DigestMismatch);
    }

    let source = compressed.0.clone();
    let target = archive.0.clone();
    tokio::task::spawn_blocking(move || decompress(&source, &target))
        .await
        .map_err(|error| FetchError::Unavailable(format!("decompress: {error}")))??;
    drop(compressed);
    Ok(archive.keep())
}

/// A file removed when dropped, unless kept.
struct Removed(PathBuf);

impl Removed {
    /// Keep the file: the caller removes it.
    fn keep(mut self) -> PathBuf {
        std::mem::take(&mut self.0)
    }
}

impl Drop for Removed {
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
        if let Err(error) = std::fs::remove_file(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, "could not remove a teammate image archive");
        }
    }
}

fn too_large() -> FetchError {
    FetchError::Unavailable("the archive is larger than any release".to_owned())
}

/// Stream `url` to `path`, returning the body's SHA-256 in lowercase hex.
async fn fetch_to(url: &str, path: &Path) -> Result<String, FetchError> {
    let client = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|error| FetchError::Unavailable(format!("http client: {error}")))?;
    // The error never carries the URL: it is presigned.
    let response =
        client.get(url).send().await.map_err(|error| {
            FetchError::Unavailable(format!("download: {}", error.without_url()))
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(FetchError::Unavailable(format!(
            "download answered {status}"
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_ARCHIVE_BYTES)
    {
        return Err(too_large());
    }
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut body = response.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|error| {
            FetchError::Unavailable(format!("download: {}", error.without_url()))
        })?;
        received = received.saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        if received > MAX_ARCHIVE_BYTES {
            return Err(too_large());
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?;
    }
    file.flush()
        .await
        .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?;
    Ok(hex::encode(hasher.finalize()))
}

/// Decompress the zstd archive at `source` into `target`, at most
/// [`MAX_IMAGE_BYTES`].
fn decompress(source: &Path, target: &Path) -> Result<(), FetchError> {
    use std::io::{Read as _, Write as _};

    let input = std::fs::File::open(source)
        .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?;
    let decoder = ruzstd::decoding::StreamingDecoder::new(std::io::BufReader::new(input))
        .map_err(|error| FetchError::Unavailable(format!("archive is not zstd: {error}")))?;
    let mut output = std::io::BufWriter::new(
        std::fs::File::create(target)
            .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?,
    );
    // One byte past the cap tells a bomb from an image exactly that size.
    let written = std::io::copy(&mut decoder.take(MAX_IMAGE_BYTES + 1), &mut output)
        .map_err(|error| FetchError::Unavailable(format!("decompress: {error}")))?;
    if written > MAX_IMAGE_BYTES {
        return Err(FetchError::Unavailable(
            "the archive decompresses to more than any image".to_owned(),
        ));
    }
    output
        .flush()
        .map_err(|error| FetchError::Unavailable(format!("archive file: {error}")))?;
    Ok(())
}

#[cfg(test)]
mod test;
