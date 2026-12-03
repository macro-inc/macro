use std::collections::BTreeMap;

use super::*;

#[test]
fn node_keys_keep_hubs_and_projects_apart() {
    assert_eq!(NodeId::Hub("b.1".into()).key(), "hub:b.1");
    assert_eq!(NodeId::Project("b.1".into()).key(), "project:b.1");
    assert_eq!(
        NodeId::Folder("urn:adsk.wipprod:fs.folder:co.x".into()).key(),
        "urn:adsk.wipprod:fs.folder:co.x"
    );
}

#[test]
fn storage_urn_splits_at_the_first_slash() {
    assert_eq!(
        StorageObject::parse("urn:adsk.objects:os.object:wip.dm.prod/dir/a b.f3d"),
        Some(StorageObject {
            bucket: "wip.dm.prod".into(),
            object: "dir/a b.f3d".into(),
        })
    );
}

#[test]
fn storage_urn_refuses_other_shapes() {
    for urn in [
        "",
        "urn:adsk.objects:os.object:",
        "urn:adsk.objects:os.object:bucket",
        "urn:adsk.objects:os.object:/object",
        "urn:adsk.objects:os.object:bucket/",
        "urn:adsk.wipprod:fs.file:vf.x?version=1",
    ] {
        assert_eq!(StorageObject::parse(urn), None, "{urn}");
    }
}

#[test]
fn signed_urls_are_https_only_and_never_shown() {
    let url = SignedUrl::parse("https://bucket.s3.amazonaws.com/o?X-Amz-Signature=secret").unwrap();
    assert_eq!(format!("{url:?}"), "SignedUrl(<redacted>)");
    // Credentials in the authority, joined here so no literal reads as an
    // address.
    let with_credentials = ["https://name:secret", "s3.example/o"].join("@");
    for raw in [
        "http://bucket.s3.amazonaws.com/o",
        with_credentials.as_str(),
        "file:///etc/passwd",
        "not a url",
    ] {
        assert!(SignedUrl::parse(raw).is_err(), "{raw}");
    }
}

fn answer(status: &str) -> SignedDownloadAnswer {
    SignedDownloadAnswer {
        status: status.into(),
        url: None,
        urls: None,
        size: None,
    }
}

fn chunks(ranges: &[(&str, &str)]) -> Option<BTreeMap<String, String>> {
    Some(
        ranges
            .iter()
            .map(|(range, url)| ((*range).to_owned(), (*url).to_owned()))
            .collect(),
    )
}

#[test]
fn complete_and_fallback_answers_fetch_their_url() {
    for status in ["complete", "fallback"] {
        let parts = download_parts(
            &SignedDownloadAnswer {
                url: Some("https://s3.example/one".into()),
                size: Some(10),
                ..answer(status)
            },
            100,
        )
        .unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].expose().as_str(), "https://s3.example/one");
    }
}

#[test]
fn chunks_are_fetched_in_byte_order_not_key_order() {
    // "10-19" sorts before "2-9" as text.
    let parts = download_parts(
        &SignedDownloadAnswer {
            urls: chunks(&[
                ("10-19", "https://s3.example/c"),
                ("0-1", "https://s3.example/a"),
                ("2-9", "https://s3.example/b"),
            ]),
            size: Some(20),
            ..answer("chunked")
        },
        100,
    )
    .unwrap();
    let order: Vec<&str> = parts.iter().map(|part| part.expose().path()).collect();
    assert_eq!(order, ["/a", "/b", "/c"]);
}

#[test]
fn a_size_over_the_limit_is_refused_before_any_url_is_read() {
    let refused = download_parts(
        &SignedDownloadAnswer {
            url: Some("not even a url".into()),
            size: Some(101),
            ..answer("complete")
        },
        100,
    );
    assert_eq!(refused.unwrap_err(), FusionError::TooLarge);
}

#[test]
fn chunks_past_the_limit_are_refused_without_a_size() {
    let refused = download_parts(
        &SignedDownloadAnswer {
            urls: chunks(&[("0-100", "https://s3.example/a")]),
            ..answer("chunked")
        },
        100,
    );
    assert_eq!(refused.unwrap_err(), FusionError::TooLarge);
}

#[test]
fn malformed_answers_are_decode_errors() {
    let cases = [
        answer("complete"),
        answer("chunked"),
        answer("pending"),
        SignedDownloadAnswer {
            urls: chunks(&[]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("1-9", "https://s3.example/a")]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("0-4", "https://s3.example/a"), ("4-9", "https://s3.example/b")]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("0-4", "https://s3.example/a"), ("6-9", "https://s3.example/b")]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("0-x", "https://s3.example/a")]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("+0-4", "https://s3.example/a")]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("0-4", "https://s3.example/a")]),
            size: Some(9),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[("0-4", "http://s3.example/a")]),
            ..answer("chunked")
        },
    ];
    for case in cases {
        assert!(
            matches!(download_parts(&case, 100), Err(FusionError::Decode(_))),
            "{case:?}"
        );
    }
}
