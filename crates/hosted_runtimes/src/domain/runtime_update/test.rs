use super::*;

const VERSION: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: VERSION.to_owned(),
        digest: "c".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
    }
}

fn origin(url: &str) -> BundleOrigin {
    BundleOrigin::new(url.parse().unwrap()).unwrap()
}

fn requesting(url: String) -> RuntimeBundle {
    RuntimeBundle { url, ..bundle() }
}

const S3: &str = "https://fixture.s3.amazonaws.com";
const LOCALSTACK: &str = "http://localstack:4566/local-teammate-runtime";

#[test]
fn a_bundle_is_valid_only_from_its_deployments_origin() {
    let path = format!("agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=fixture");
    // The S3 bucket, virtual-hosted, with or without the root's slash.
    assert!(bundle().valid(&origin(S3)));
    assert!(bundle().valid(&origin(&format!("{S3}/"))));
    // LocalStack, path-style: the bucket is the path, the port is LocalStack's.
    assert!(requesting(format!("{LOCALSTACK}/{path}")).valid(&origin(LOCALSTACK)));

    for (url, against) in [
        // Another host, scheme or port than the deployment's.
        (format!("https://other.s3.amazonaws.com/{path}"), S3),
        (format!("http://fixture.s3.amazonaws.com/{path}"), S3),
        (format!("https://fixture.s3.amazonaws.com:8443/{path}"), S3),
        (
            format!("https://localstack:4566/local-teammate-runtime/{path}"),
            LOCALSTACK,
        ),
        (
            format!("http://localstack/local-teammate-runtime/{path}"),
            LOCALSTACK,
        ),
        // Another bucket below the same path-style origin, or none.
        (
            format!("http://localstack:4566/other-bucket/{path}"),
            LOCALSTACK,
        ),
        (format!("http://localstack:4566/{path}"), LOCALSTACK),
        // A prefix before the bundle on a virtual-hosted origin.
        (format!("{S3}/prefix/{path}"), S3),
        // The local origin's URL never passes for the deployed one.
        (format!("{LOCALSTACK}/{path}"), S3),
        // Credentials that would name another host to a careless parser.
        (
            format!("https://fixture.s3.amazonaws.com@evil.example/{path}"),
            S3,
        ),
    ] {
        assert!(
            !requesting(url.clone()).valid(&origin(against)),
            "{url} from {against}"
        );
    }
}

#[test]
fn a_bundle_keeps_its_version_digest_and_signature_from_any_origin() {
    let other = "dddddddddddddddddddddddddddddddddddddddd";
    for broken in [
        // The URL names another version's bundle.
        RuntimeBundle {
            url: format!(
                "{S3}/agent-runtime-bundles/{other}/runtime.tar.zst?X-Amz-Signature=fixture"
            ),
            ..bundle()
        },
        // Unsigned.
        requesting(format!(
            "{S3}/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Expires=1"
        )),
        // A fragment.
        requesting(format!(
            "{S3}/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=fixture#x"
        )),
        RuntimeBundle {
            digest: "C".repeat(64),
            ..bundle()
        },
        RuntimeBundle {
            version: VERSION[..39].to_owned(),
            ..bundle()
        },
    ] {
        assert!(!broken.well_formed(), "{}", broken.url);
        assert!(!broken.valid(&origin(S3)), "{}", broken.url);
    }
}

#[test]
fn an_origin_is_an_http_host_and_a_path_only() {
    for url in [
        "ftp://fixture.s3.amazonaws.com",
        "https://user@fixture.s3.amazonaws.com",
        "https://fixture.s3.amazonaws.com/?x=1",
        "https://fixture.s3.amazonaws.com/#x",
        "file:///tmp/bucket",
    ] {
        assert!(BundleOrigin::new(url.parse().unwrap()).is_err(), "{url}");
    }
}
