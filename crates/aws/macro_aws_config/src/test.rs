use super::*;

#[cfg(any(feature = "s3", feature = "sqs"))]
mod transport;

#[test]
fn test_transform_path_style_localstack() {
    let input = "http://localstack:4566/doc-storage/macro%7Cteo%40macro.com/doc/1?x-id=PutObject";
    let expected = "http://localhost:4566/doc-storage/macro%7Cteo%40macro.com/doc/1?x-id=PutObject";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_path_style_localhost() {
    let input = "http://localhost:4566/doc-storage/macro%7Cteo%40macro.com/doc/1?x-id=PutObject";
    let expected = "http://localhost:4566/doc-storage/macro%7Cteo%40macro.com/doc/1?x-id=PutObject";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_presigned_url_with_query_params_localstack() {
    let input = "http://static-file-storage.localstack:4566/file/a31e9af3-dd26-4531-b367-bfbbbac706cc?x-id=PutObject&X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=ANOTREAL%2F20260203%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20260203T184319Z&X-Amz-Expires=120&X-Amz-SignedHeaders=content-type%3Bhost&X-Amz-Signature=deed6b123a18335b61567eaf8ddb7ea6e00bf264cfd80cb0f4031860235dc077";

    let expected = "http://localhost:4566/static-file-storage/file/a31e9af3-dd26-4531-b367-bfbbbac706cc?x-id=PutObject&X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=ANOTREAL%2F20260203%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20260203T184319Z&X-Amz-Expires=120&X-Amz-SignedHeaders=content-type%3Bhost&X-Amz-Signature=deed6b123a18335b61567eaf8ddb7ea6e00bf264cfd80cb0f4031860235dc077";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_presigned_url_with_query_params_localhost() {
    let input = "http://static-file-storage.localhost:4566/file/a31e9af3-dd26-4531-b367-bfbbbac706cc?x-id=PutObject&X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=ANOTREAL%2F20260203%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20260203T184319Z&X-Amz-Expires=120&X-Amz-SignedHeaders=content-type%3Bhost&X-Amz-Signature=deed6b123a18335b61567eaf8ddb7ea6e00bf264cfd80cb0f4031860235dc077";

    let expected = "http://localhost:4566/static-file-storage/file/a31e9af3-dd26-4531-b367-bfbbbac706cc?x-id=PutObject&X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=ANOTREAL%2F20260203%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20260203T184319Z&X-Amz-Expires=120&X-Amz-SignedHeaders=content-type%3Bhost&X-Amz-Signature=deed6b123a18335b61567eaf8ddb7ea6e00bf264cfd80cb0f4031860235dc077";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_simple_url_localstack() {
    let input = "http://my-bucket.localstack:4566/some/path/to/file.txt";
    let expected = "http://localhost:4566/my-bucket/some/path/to/file.txt";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_simple_url_localhost() {
    let input = "http://my-bucket.localhost:4566/some/path/to/file.txt";
    let expected = "http://localhost:4566/my-bucket/some/path/to/file.txt";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_root_path() {
    let input = "http://bucket.localstack:4566/";
    let expected = "http://localhost:4566/bucket/";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_no_path() {
    let input = "http://bucket.localhost:4566";
    let expected = "http://localhost:4566/bucket/";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_with_simple_query() {
    let input = "http://test-bucket.localstack:4566/key?versionId=123";
    let expected = "http://localhost:4566/test-bucket/key?versionId=123";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_with_simple_query_localhost() {
    let input = "http://test-bucket.localhost:4566/key?versionId=123";
    let expected = "http://localhost:4566/test-bucket/key?versionId=123";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_default_port_localstack() {
    let input = "http://bucket.localstack/path/file.txt";
    let expected = "http://localhost:4566/bucket/path/file.txt";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_transform_url_default_port_localhost() {
    let input = "http://bucket.localhost/path/file.txt";
    let expected = "http://localhost:4566/bucket/path/file.txt";

    let result = transform_local_url(input, None);
    assert_eq!(result, expected);
}

#[test]
fn test_internal_fetch_rewrites_localhost_to_localstack() {
    let input = "http://localhost:4566/doc-storage/macro%7Cteo%40macro.com/doc/1";
    let expected = "http://localstack:4566/doc-storage/macro%7Cteo%40macro.com/doc/1";

    let result = transform_internal_url(input, "http://localstack:4566", None);
    assert_eq!(result, expected);
}

#[test]
fn test_internal_fetch_preserves_query_params() {
    let input = "http://localhost:4566/doc-storage/key?versionId=123";
    let expected = "http://localstack:4566/doc-storage/key?versionId=123";

    let result = transform_internal_url(input, "http://localstack:4566", None);
    assert_eq!(result, expected);
}

#[test]
fn test_internal_fetch_localstack_is_idempotent() {
    let input = "http://localstack:4566/doc-storage/key";
    let expected = "http://localstack:4566/doc-storage/key";

    let result = transform_internal_url(input, "http://localstack:4566", None);
    assert_eq!(result, expected);
}

#[test]
fn test_internal_fetch_leaves_remote_url_untouched() {
    let input = "https://d123.cloudfront.net/doc-storage/key?Signature=abc";
    let expected = "https://d123.cloudfront.net/doc-storage/key?Signature=abc";

    let result = transform_internal_url(input, "http://localstack:4566", None);
    assert_eq!(result, expected);
}

#[test]
fn named_instance_uses_public_port_and_preserves_signature_and_encoded_key() {
    for input in [
        "http://localstack:4566/static-file-storage/file/pasted%20image.png?X-Amz-Signature=test&x-id=PutObject",
        "http://static-file-storage.localstack:4566/file/pasted%20image.png?X-Amz-Signature=test&x-id=PutObject",
    ] {
        let public = transform_local_url(input, Some("http://localhost:29806"));
        assert_eq!(
            public,
            "http://localhost:29806/static-file-storage/file/pasted%20image.png?X-Amz-Signature=test&x-id=PutObject"
        );
        assert_eq!(
            transform_internal_url(&public, "http://localstack:4566", None),
            "http://localstack:4566/static-file-storage/file/pasted%20image.png?X-Amz-Signature=test&x-id=PutObject"
        );
    }
}

#[test]
fn host_process_keeps_its_configured_localstack_endpoint_for_internal_fetch() {
    let input = "http://localhost:29806/doc-storage/key";
    assert_eq!(
        transform_internal_url(input, "http://localhost:29806", None),
        input
    );
}

#[test]
fn https_storage_proxy_round_trips_encoded_keys_and_presigned_queries() {
    let endpoint = "https://dev-machine:21909/local-storage";
    let internal = "http://localstack:4566/doc-storage/macro%7Cuser%40example.com/image/10?X-Amz-Signature=test&x-id=PutObject";
    let public = transform_local_url(internal, Some(endpoint));
    assert_eq!(
        public,
        "https://dev-machine:21909/local-storage/doc-storage/macro%7Cuser%40example.com/image/10?X-Amz-Signature=test&x-id=PutObject"
    );
    assert_eq!(
        transform_internal_url(&public, "http://localstack:4566", Some(endpoint)),
        internal
    );
}

#[test]
fn storage_proxy_rewrite_is_scoped_to_its_origin_and_path() {
    let endpoint = "https://dev-machine:21909/local-storage";
    for input in [
        "https://other-machine:21909/local-storage/doc-storage/key",
        "https://dev-machine:21909/local-storage-other/key",
        "https://dev-machine:21909/dss/documents/key",
    ] {
        assert_eq!(
            transform_internal_url(input, "http://localstack:4566", Some(endpoint)),
            input
        );
    }
}

#[test]
fn test_transform_leaves_an_endpoint_by_address_alone() {
    let input = "http://127.0.0.1:41873/email-attachments/draft/1?x-id=PutObject";

    assert_eq!(transform_local_url(input, None), input);
    assert_eq!(
        transform_local_url(input, Some("https://devbox:8443/local-storage")),
        input
    );
}

fn unix_time(seconds: u64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)
}

fn signature_of(url: &str) -> String {
    let parsed = url::Url::parse(url).expect("url");
    parsed
        .query_pairs()
        .find(|(name, _)| name == "X-Amz-Signature")
        .map(|(_, value)| value.into_owned())
        .expect("signed url has a signature")
}

const PROXIED_URL: &str = "https://dev-machine:21909/local-storage/doc-storage/owner/doc/7";

fn sign_proxied(
    flag: Option<&str>,
    public_url: &str,
) -> Result<Option<String>, LocalObjectSigningError> {
    sign_when_enabled(
        true,
        flag,
        public_url,
        Some("https://dev-machine:21909/local-storage"),
        3600,
        unix_time(1_770_144_199),
    )
}

#[test]
fn local_signing_is_off_unless_the_flag_is_true() {
    for flag in [None, Some("false")] {
        assert_eq!(sign_proxied(flag, PROXIED_URL).unwrap(), None);
    }
    assert_eq!(
        sign_when_enabled(false, Some("true"), PROXIED_URL, None, 3600, unix_time(0)).unwrap(),
        None
    );
    assert!(matches!(
        sign_proxied(Some("yes"), PROXIED_URL),
        Err(LocalObjectSigningError::InvalidFlag)
    ));
}

#[test]
fn enabled_signing_keeps_the_public_url_and_adds_a_sigv4_query() {
    let signed = sign_proxied(Some("true"), PROXIED_URL).unwrap().unwrap();
    let (base, query) = signed.split_once('?').expect("has a query");
    assert_eq!(base, PROXIED_URL);
    let names: Vec<&str> = query
        .split('&')
        .filter_map(|pair| pair.split_once('=').map(|(name, _)| name))
        .collect();
    assert_eq!(
        names,
        [
            "X-Amz-Algorithm",
            "X-Amz-Credential",
            "X-Amz-Date",
            "X-Amz-Expires",
            "X-Amz-SignedHeaders",
            "X-Amz-Signature"
        ]
    );
    assert!(query.contains("X-Amz-Credential=ANOTREAL%2F20260203%2Fus-east-1%2Fs3%2Faws4_request"));
    assert!(query.contains("X-Amz-Expires=3600&"));
}

/// The proxy strips its prefix and forwards the public Host unchanged, so the
/// signature is for the public host and the unprefixed path.
#[test]
fn proxied_url_is_signed_for_the_public_host_and_stripped_path() {
    let proxied = sign_proxied(Some("true"), PROXIED_URL).unwrap().unwrap();
    let received = sign_proxied(
        Some("true"),
        "https://dev-machine:21909/doc-storage/owner/doc/7",
    )
    .unwrap()
    .unwrap();
    assert_eq!(signature_of(&proxied), signature_of(&received));

    let other_host = sign_proxied(
        Some("true"),
        "https://localstack:4566/doc-storage/owner/doc/7",
    )
    .unwrap()
    .unwrap();
    assert_ne!(signature_of(&proxied), signature_of(&other_host));
}

/// Attachment keys are `urlencoding::encode`d, so `/` is `%2F`. The path is
/// signed as sent: the signature differs from the one for the decoded path.
#[test]
fn encoded_attachment_key_is_signed_as_sent() {
    let key = "temp/1/2-r\u{e9}sum\u{e9} v1.pdf";
    let encoded = format!(
        "https://dev-machine:21909/local-storage/email-attachments/{}",
        urlencoding::encode(key)
    );
    let signed = sign_proxied(Some("true"), &encoded).unwrap().unwrap();
    assert!(signed.starts_with(&format!("{encoded}?")));

    let segmented = sign_proxied(
        Some("true"),
        "https://dev-machine:21909/local-storage/email-attachments/temp/1/2-r%C3%A9sum%C3%A9%20v1.pdf",
    )
    .unwrap()
    .unwrap();
    assert_ne!(signature_of(&signed), signature_of(&segmented));
}

#[test]
fn enabled_signing_fails_instead_of_returning_an_unsigned_url() {
    for url in [
        "https://dev-machine:21909/local-storage/doc-storage/key?x=1",
        "not a url",
    ] {
        assert!(matches!(
            sign_proxied(Some("true"), url),
            Err(LocalObjectSigningError::UnsignableUrl(_))
        ));
    }
}
