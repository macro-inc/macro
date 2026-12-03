use std::collections::BTreeMap;

use super::*;

fn aps() -> ApiBase {
    ApiBase::from_override(None).unwrap()
}

#[test]
fn the_base_is_autodesk_unless_overridden() {
    assert_eq!(
        aps().endpoint(&[]).as_str(),
        "https://developer.api.autodesk.com/"
    );
    let mock = ApiBase::from_override(Some("http://127.0.0.1:4010")).unwrap();
    assert_eq!(
        mock.endpoint(&["project", "v1", "hubs"]).as_str(),
        "http://127.0.0.1:4010/project/v1/hubs"
    );
}

#[test]
fn a_base_path_prefixes_every_request() {
    let mock = ApiBase::parse("http://127.0.0.1:4010/aps/").unwrap();
    assert_eq!(
        mock.endpoint(&["project", "v1", "hubs"]).as_str(),
        "http://127.0.0.1:4010/aps/project/v1/hubs"
    );
}

#[test]
fn each_segment_is_encoded_on_its_own() {
    let url = aps().endpoint(&[
        "data",
        "v1",
        "projects",
        "b.1",
        "folders",
        "urn:adsk.wipprod:fs.folder:co.x?version=1",
        "contents",
    ]);
    assert_eq!(
        url.path(),
        "/data/v1/projects/b.1/folders/urn:adsk.wipprod:fs.folder:co.x%3Fversion=1/contents"
    );
    let object = aps().endpoint(&["oss", "v2", "buckets", "b", "objects", "dir/a b.f3d"]);
    assert_eq!(object.path(), "/oss/v2/buckets/b/objects/dir%2Fa%20b.f3d");
}

#[test]
fn a_base_must_be_plain_http_or_https() {
    let with_credentials = ["https://name:secret", "aps.example"].join("@");
    for raw in [
        "ftp://aps.example",
        "https://aps.example/?q=1",
        "https://aps.example/#f",
        with_credentials.as_str(),
        "/relative",
        "not a url",
    ] {
        assert!(ApiBase::parse(raw).is_err(), "{raw}");
    }
}

#[test]
fn plain_http_is_fetched_only_from_the_base_origin() {
    let mock = ApiBase::parse("http://127.0.0.1:4010").unwrap();
    assert!(SignedUrl::parse("http://127.0.0.1:4010/mock-signed-s3/o?sig=1", &mock).is_ok());
    for other in [
        "http://127.0.0.1:4011/mock-signed-s3/o",
        "http://localhost:4010/mock-signed-s3/o",
        "http://s3.example/o",
    ] {
        assert!(SignedUrl::parse(other, &mock).is_err(), "{other}");
    }
    // Over https any host is fetched, whatever the base.
    assert!(SignedUrl::parse("https://s3.example/o", &mock).is_ok());
    assert!(SignedUrl::parse("https://s3.example/o", &aps()).is_ok());
    // Autodesk's own https origin never lets plain http through.
    assert!(SignedUrl::parse("http://developer.api.autodesk.com/o", &aps()).is_err());
    let with_credentials = ["http://name:secret", "127.0.0.1:4010/o"].join("@");
    assert!(SignedUrl::parse(&with_credentials, &mock).is_err());
}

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
    let url = SignedUrl::parse(
        "https://bucket.s3.amazonaws.com/o?X-Amz-Signature=secret",
        &aps(),
    )
    .unwrap();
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
        assert!(SignedUrl::parse(raw, &aps()).is_err(), "{raw}");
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
            &aps(),
        )
        .unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].url.expose().as_str(), "https://s3.example/one");
        assert_eq!(parts[0].len, Some(10));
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
        &aps(),
    )
    .unwrap();
    let order: Vec<(&str, Option<u64>)> = parts
        .iter()
        .map(|part| (part.url.expose().path(), part.len))
        .collect();
    assert_eq!(order, [("/a", Some(2)), ("/b", Some(8)), ("/c", Some(10))]);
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
        &aps(),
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
        &aps(),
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
            urls: chunks(&[
                ("0-4", "https://s3.example/a"),
                ("4-9", "https://s3.example/b"),
            ]),
            ..answer("chunked")
        },
        SignedDownloadAnswer {
            urls: chunks(&[
                ("0-4", "https://s3.example/a"),
                ("6-9", "https://s3.example/b"),
            ]),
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
            matches!(
                download_parts(&case, 100, &aps()),
                Err(FusionError::Decode(_))
            ),
            "{case:?}"
        );
    }
}

#[test]
fn a_download_answer_debug_never_shows_its_urls() {
    let shown = format!(
        "{:?}",
        SignedDownloadAnswer {
            url: Some("https://s3.example/one?X-Amz-Signature=secret-one".into()),
            urls: chunks(&[("0-4", "https://s3.example/a?X-Amz-Signature=secret-two")]),
            size: Some(5),
            ..answer("chunked")
        }
    );
    assert!(!shown.contains("secret"), "{shown}");
    assert!(
        shown.contains("chunked") && shown.contains("0-4"),
        "{shown}"
    );
}
