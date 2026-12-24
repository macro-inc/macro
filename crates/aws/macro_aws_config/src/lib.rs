#![deny(missing_docs)]

//! This crate creates a standard way to make AWS configs.

pub use aws_config::SdkConfig;
use macro_env_var::maybe_env_var;

maybe_env_var! {
    #[derive(Clone)]
    pub struct LocalAwsUrl;
}

maybe_env_var! {
    /// Browser-facing LocalStack endpoint, including any reverse-proxy path prefix.
    #[derive(Clone)]
    pub struct LocalAwsPublicUrl;
}

/// Creates an S3 client
#[cfg(feature = "s3")]
pub async fn s3_client() -> aws_sdk_s3::Client {
    let s3_config = aws_sdk_s3::config::Builder::from(&get_macro_aws_config().await)
        .force_path_style(is_local_aws())
        .build();
    aws_sdk_s3::Client::from_conf(s3_config)
}

/// Creates an SQS client
#[cfg(feature = "sqs")]
pub async fn sqs_client() -> aws_sdk_sqs::Client {
    aws_sdk_sqs::Client::new(&get_macro_aws_config().await)
}

/// Creates a aws_config to use.
/// If you provide `LOCAL_AWS_URL` environment variable we create a local aws
/// config with test credentials.
/// Otherwise we load normally.
pub async fn get_macro_aws_config() -> aws_config::SdkConfig {
    if let Some(local_aws_url) = LocalAwsUrl::new() {
        local_aws_config(local_aws_url.as_ref()).await
    } else {
        aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region("us-east-1")
            .load()
            .await
    }
}

/// Creates an AWS SDK config pointed at a LocalStack endpoint.
pub async fn local_aws_config(local_aws_url: &str) -> aws_config::SdkConfig {
    aws_config::defaults(aws_config::BehaviorVersion::latest())
        .region(LOCAL_AWS_REGION)
        .test_credentials()
        .endpoint_url(local_aws_url)
        .load()
        .await
}

/// Returns if the aws config is local or not
pub fn is_local_aws() -> bool {
    LocalAwsUrl::new().is_some()
}

/// internal method to transform the local aws url
fn transform_local_url(url: &str, public_url: Option<&str>) -> String {
    // NOTE: it is ok to use expect as this is only run locally
    let parsed = url::Url::parse(url).expect("valid url");
    let host = parsed.host_str().unwrap();
    let port = parsed.port().unwrap_or(4566);
    let path = parsed.path();
    let query = parsed.query().map(|q| format!("?{q}")).unwrap_or_default();

    let origin = public_url
        .map(|url| url.trim_end_matches('/').to_owned())
        .unwrap_or_else(|| format!("http://localhost:{port}"));

    // Path-style LocalStack URLs generated inside Docker use `localstack` as
    // the host, which the browser on the host machine cannot resolve. Keep the
    // existing path (`/{bucket}/{key}`) and use the browser-facing origin.
    if host == "localstack" || host == "localhost" {
        return format!("{origin}{path}{query}");
    }

    // hostname should be in the form {asset}.localstack or {asset}.localhost;
    // any other endpoint (a test's own, by address) is reachable as it is.
    let Some(asset) = host
        .strip_suffix(".localstack")
        .or_else(|| host.strip_suffix(".localhost"))
    else {
        return url.to_owned();
    };

    format!("{origin}/{asset}{path}{query}")
}

/// Transforms a localstack url into one that will work within the app
/// For example, presigned urls for localstack come out as `http://{BUCKET_NAME}.localstack:{PORT}`
/// but we need them to be formulated as `http://localhost:{PORT}/bucket-name`.
/// `LOCAL_AWS_PUBLIC_URL`, when set by the local stack, supplies the browser-facing
/// endpoint so named instances can use their HTTPS storage proxy.
pub fn transform_aws_url(url: &str) -> String {
    if is_local_aws() {
        let public_url = LocalAwsPublicUrl::new();
        return transform_local_url(url, public_url.as_ref().map(|url| url.as_ref()));
    }
    url.to_string()
}

/// internal method to transform a browser-facing local url into one reachable
/// from inside the docker network
fn transform_internal_url(url: &str, local_aws_url: &str, public_url: Option<&str>) -> String {
    // NOTE: it is ok to use expect as this is only run locally
    let parsed = url::Url::parse(url).expect("valid url");
    let host = parsed.host_str().unwrap();
    let path = parsed.path();
    let query = parsed.query().map(|q| format!("?{q}")).unwrap_or_default();

    // The HTTPS app proxy exposes storage below a path prefix. Match only
    // that configured endpoint and remove its prefix before calling S3.
    if let Some(public) = public_url.and_then(|url| url::Url::parse(url).ok())
        && parsed.origin() == public.origin()
        && let Some(key) = path.strip_prefix(&format!("{}/", public.path().trim_end_matches('/')))
    {
        return format!("{}/{key}{query}", local_aws_url.trim_end_matches('/'));
    }

    // Browser-facing local URLs use `localhost`, which inside a container
    // resolves to the container itself. Use the SDK endpoint, including its
    // internal port, so service-to-service fetches reach LocalStack. Leave any other
    // host untouched.
    if host == "localhost" || host == "localstack" {
        return format!("{}{path}{query}", local_aws_url.trim_end_matches('/'));
    }

    url.to_string()
}

/// Transforms a browser-facing local URL into one reachable from inside the
/// app's own containers when fetching an object server-side.
///
/// The inverse of [`transform_aws_url`]: remove the configured public endpoint's
/// origin and proxy prefix so container clients reach LocalStack directly.
/// Legacy localhost URLs are also supported. No-op outside local AWS.
pub fn transform_aws_url_for_internal_fetch(url: &str) -> String {
    if let Some(local_aws_url) = LocalAwsUrl::new() {
        let public_url = LocalAwsPublicUrl::new();
        return transform_internal_url(
            url,
            local_aws_url.as_ref(),
            public_url.as_ref().map(|url| url.as_ref()),
        );
    }
    url.to_string()
}

maybe_env_var! {
    /// Opt-in flag (`true` or `false`) for signing local object and attachment URLs.
    struct LocalAwsSignObjectUrls;
}

/// The region local AWS clients use, and so the one a local signature is scoped to.
const LOCAL_AWS_REGION: &str = "us-east-1";

/// Why a local object URL could not be signed.
#[derive(Debug, thiserror::Error)]
pub enum LocalObjectSigningError {
    /// `LOCAL_AWS_SIGN_OBJECT_URLS` holds something other than `true` or `false`.
    #[error("LOCAL_AWS_SIGN_OBJECT_URLS must be true or false")]
    InvalidFlag,
    /// The URL is not an absolute URL without a query.
    #[error("local object url cannot be signed: {0}")]
    UnsignableUrl(String),
    /// The signer rejected the request.
    #[error("local object url signing failed: {0}")]
    Signing(String),
}

/// Adds a SigV4 GET query to a browser-facing local object URL.
///
/// Off by default: returns `Ok(None)` outside local AWS or unless
/// `LOCAL_AWS_SIGN_OBJECT_URLS=true`, and callers keep their current URL. When
/// enabled the URL is presigned with the credentials the local AWS config uses,
/// and the URL then expires after `expires_in_seconds`. A signing failure is an
/// error, never an unsigned URL.
///
/// The signature covers the request the storage endpoint receives: the public
/// host (the proxy forwards it unchanged) and the path without the
/// `LOCAL_AWS_PUBLIC_URL` proxy prefix. The URL path must already be
/// percent-encoded, as it is signed exactly as given.
pub fn sign_local_object_get(
    public_url: &str,
    expires_in_seconds: u64,
) -> Result<Option<String>, LocalObjectSigningError> {
    let flag = LocalAwsSignObjectUrls::new();
    let public_aws_url = LocalAwsPublicUrl::new();
    sign_when_enabled(
        is_local_aws(),
        flag.as_ref().map(|value| value.as_ref()),
        public_url,
        public_aws_url.as_ref().map(|url| url.as_ref()),
        expires_in_seconds,
        std::time::SystemTime::now(),
    )
}

fn sign_when_enabled(
    is_local: bool,
    flag: Option<&str>,
    public_url: &str,
    public_aws_url: Option<&str>,
    expires_in_seconds: u64,
    time: std::time::SystemTime,
) -> Result<Option<String>, LocalObjectSigningError> {
    if !is_local {
        return Ok(None);
    }
    let enabled = flag
        .map(str::parse::<bool>)
        .transpose()
        .map_err(|_| LocalObjectSigningError::InvalidFlag)?
        .unwrap_or(false);
    if !enabled {
        return Ok(None);
    }
    presign_local_get(public_url, public_aws_url, expires_in_seconds, time).map(Some)
}

/// The URL the storage endpoint receives for a browser-facing one: the same
/// host, without the proxy prefix of the configured public endpoint.
fn received_url(public_url: &url::Url, public_aws_url: Option<&str>) -> url::Url {
    let Some(public) = public_aws_url.and_then(|url| url::Url::parse(url).ok()) else {
        return public_url.clone();
    };
    let prefix = format!("{}/", public.path().trim_end_matches('/'));
    let Some(path) = public_url.path().strip_prefix(&prefix) else {
        return public_url.clone();
    };
    if public_url.origin() != public.origin() {
        return public_url.clone();
    }
    let mut received = public_url.clone();
    received.set_path(&format!("/{path}"));
    received
}

fn presign_local_get(
    public_url: &str,
    public_aws_url: Option<&str>,
    expires_in_seconds: u64,
    time: std::time::SystemTime,
) -> Result<String, LocalObjectSigningError> {
    use aws_sigv4::http_request::{
        PercentEncodingMode, SignableBody, SignableRequest, SignatureLocation, SigningSettings,
        UriPathNormalizationMode, sign,
    };

    let unsignable = |reason: &str| LocalObjectSigningError::UnsignableUrl(reason.to_string());
    let parsed = url::Url::parse(public_url).map_err(|error| unsignable(&error.to_string()))?;
    if parsed.query().is_some() {
        return Err(unsignable("it already has a query"));
    }
    let received = received_url(&parsed, public_aws_url);

    // S3 settings: single percent-encoding, no path normalization, unsigned payload.
    let mut settings = SigningSettings::default();
    settings.signature_location = SignatureLocation::QueryParams;
    settings.expires_in = Some(std::time::Duration::from_secs(expires_in_seconds));
    settings.percent_encoding_mode = PercentEncodingMode::Single;
    settings.uri_path_normalization_mode = UriPathNormalizationMode::Disabled;

    // The same credentials `local_aws_config` gives the SDK.
    let identity = aws_credential_types::Credentials::for_tests().into();
    let params = aws_sigv4::sign::v4::SigningParams::builder()
        .identity(&identity)
        .region(LOCAL_AWS_REGION)
        .name("s3")
        .time(time)
        .settings(settings)
        .build()
        .map_err(|error| LocalObjectSigningError::Signing(error.to_string()))?
        .into();
    let request = SignableRequest::new(
        "GET",
        received.as_str(),
        std::iter::empty(),
        SignableBody::UnsignedPayload,
    )
    .map_err(|error| LocalObjectSigningError::Signing(error.to_string()))?;
    let (instructions, _signature) = sign(request, &params)
        .map_err(|error| LocalObjectSigningError::Signing(error.to_string()))?
        .into_parts();

    let query = instructions
        .into_parts()
        .1
        .iter()
        .map(|(name, value)| {
            let value: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
            format!("{name}={value}")
        })
        .collect::<Vec<_>>()
        .join("&");
    Ok(format!("{public_url}?{query}"))
}

#[cfg(test)]
mod test;
