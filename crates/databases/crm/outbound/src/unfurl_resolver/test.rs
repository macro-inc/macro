use super::*;
use {unfurl_core::models::GetUnfurlResponse, unfurl_core::models::UnfurlErr};

struct WebsiteMetadata(GetUnfurlResponse);

impl UnfurlService for WebsiteMetadata {
    async fn unfurl(&self, url: &str) -> Result<GetUnfurlResponse, UnfurlErr> {
        assert_eq!(url, "https://example.com");
        Ok(self.0.clone())
    }
}

#[tokio::test]
async fn homepage_metadata_supplies_company_name_description_and_icon() {
    let resolver =
        UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata(GetUnfurlResponse {
            title: "  Example  ".into(),
            description: Some("Example description".into()),
            favicon_url: Some("https://example.com/icon.png".into()),
            ..Default::default()
        })));

    let DomainResolution::Resolved(metadata) = resolver.resolve("example.com").await else {
        panic!("website metadata should resolve the company");
    };
    assert_eq!(
        *metadata,
        DomainMetadata {
            name: Some("Example".into()),
            description: Some("Example description".into()),
            icon_url: Some("https://example.com/icon.png".into()),
            ..Default::default()
        }
    );
}

#[tokio::test]
async fn successful_empty_pages_do_not_turn_fallback_urls_into_company_names() {
    for title in ["https://example.com", "  https://example.com  ", "  "] {
        let resolver =
            UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata(GetUnfurlResponse {
                title: title.into(),
                ..Default::default()
            })));
        let DomainResolution::Resolved(metadata) = resolver.resolve("example.com").await else {
            panic!("a successful page without metadata is a resolved negative-cache entry");
        };
        assert_eq!(*metadata, DomainMetadata::default());
    }
}

struct UnavailableWebsite;

impl UnfurlService for UnavailableWebsite {
    async fn unfurl(&self, _url: &str) -> Result<GetUnfurlResponse, UnfurlErr> {
        Err(UnfurlErr::Fetch(anyhow::anyhow!("website unavailable")))
    }
}

#[tokio::test]
async fn failed_fetch_stays_retryable_instead_of_resolving_an_empty_company() {
    let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(UnavailableWebsite));
    assert!(matches!(
        resolver.resolve("example.com").await,
        DomainResolution::Unavailable
    ));
}

#[cfg(feature = "logo_images")]
#[tokio::test]
async fn company_logo_import_uses_the_proxy_and_copies_bytes_under_the_callers_ownership() {
    use crate::company_logo_images::StaticCompanyLogoImages;
    use crm_core::company_logo::CompanyLogoImages;
    use static_file_service_client::StaticFileServiceClient;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_bytes, header, method, path, query_param},
    };

    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let png = encoded.into_inner();
    let proxy = MockServer::start().await;
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy"))
        .and(query_param("url", "https://example.com/logo.png"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(png.clone())
                .insert_header("content-type", "image/png"),
        )
        .expect(1)
        .mount(&proxy)
        .await;
    Mock::given(method("PUT"))
        .and(path("/internal/file"))
        .and(header("x-internal-macro-user-id", "macro|user@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000077",
            "upload_url": format!("{}/upload", storage.uri()),
            "file_location": format!("{}/file/logo", storage.uri()),
        })))
        .expect(1)
        .mount(&storage)
        .await;
    Mock::given(method("PUT"))
        .and(path("/upload"))
        .and(header("content-type", "image/png"))
        .and(body_bytes(png))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&storage)
        .await;
    let images = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), storage.uri()),
        &proxy.uri(),
    )
    .unwrap();
    assert_eq!(
        images
            .copy_public_image("macro|user@example.com", "https://example.com/logo.png")
            .await
            .unwrap(),
        uuid::Uuid::from_u128(0x77)
    );
}

#[cfg(feature = "logo_images")]
#[tokio::test]
async fn company_logo_import_rejects_failed_empty_active_or_oversized_images_before_storage() {
    use crate::company_logo_images::StaticCompanyLogoImages;
    use crm_core::company_logo::CompanyLogoImages;
    use static_file_service_client::StaticFileServiceClient;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    let storage = MockServer::start().await;
    for response in [
        ResponseTemplate::new(200)
            .set_body_bytes(b"<html>not an image</html>")
            .insert_header("content-type", "image/png"),
        ResponseTemplate::new(200)
            .set_body_bytes(b"\x89PNG\r\n\x1a\n")
            .insert_header("content-type", "image/png"),
        ResponseTemplate::new(403),
        ResponseTemplate::new(302).insert_header("location", "http://127.0.0.1:9/private"),
        ResponseTemplate::new(200).insert_header("content-type", "image/png"),
        ResponseTemplate::new(200)
            .set_body_bytes(b"<svg/>")
            .insert_header("content-type", "image/svg+xml"),
        ResponseTemplate::new(200)
            .set_body_bytes(vec![0; 2 * 1024 * 1024 + 1])
            .insert_header("content-type", "image/png"),
    ] {
        let proxy = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/proxy"))
            .respond_with(response)
            .expect(1)
            .mount(&proxy)
            .await;
        let images = StaticCompanyLogoImages::new(
            StaticFileServiceClient::new("test-key".into(), storage.uri()),
            &proxy.uri(),
        )
        .unwrap();
        assert!(matches!(
            images
                .copy_public_image("macro|user@example.com", "https://example.com/logo.png")
                .await,
            Err(crm_core::model::CrmError::InvalidRequest(_))
        ));
    }
    for status in [429, 500, 503] {
        let proxy = MockServer::start().await;
        let response = if status == 429 {
            ResponseTemplate::new(status).insert_header("retry-after", "12")
        } else {
            ResponseTemplate::new(status)
        };
        Mock::given(method("GET"))
            .and(path("/proxy"))
            .respond_with(response)
            .mount(&proxy)
            .await;
        let images = StaticCompanyLogoImages::new(
            StaticFileServiceClient::new("test-key".into(), storage.uri()),
            &proxy.uri(),
        )
        .unwrap();
        let error = images
            .copy_public_image("macro|user@example.com", "https://example.com/logo.png")
            .await
            .unwrap_err();
        if status == 429 {
            assert!(matches!(
                error,
                crm_core::model::CrmError::Upstream(upstream_error::UpstreamError {
                    failure: upstream_error::UpstreamFailure::RateLimited {
                        retry_after: Some(delay)
                    },
                    ..
                }) if delay == std::time::Duration::from_secs(12)
            ));
        } else {
            assert!(matches!(
                error,
                crm_core::model::CrmError::Upstream(upstream_error::UpstreamError {
                    failure: upstream_error::UpstreamFailure::Unavailable,
                    ..
                })
            ));
        }
    }
    let closed_port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let unreachable = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), storage.uri()),
        &format!("http://127.0.0.1:{closed_port}"),
    )
    .unwrap();
    assert!(matches!(
        unreachable
            .copy_public_image("macro|user@example.com", "https://example.com/logo.png")
            .await,
        Err(crm_core::model::CrmError::Upstream(
            upstream_error::UpstreamError {
                failure: upstream_error::UpstreamFailure::Unavailable,
                ..
            }
        ))
    ));
    assert!(storage.received_requests().await.unwrap().is_empty());
}

#[cfg(feature = "logo_images")]
#[tokio::test]
async fn uploaded_company_logo_validation_checks_stored_raster_bytes() {
    use crate::company_logo_images::StaticCompanyLogoImages;
    use crm_core::company_logo::CompanyLogoImages;
    use static_file_service_client::StaticFileServiceClient;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_bytes, header, method, path},
    };

    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();
    let png = encoded.into_inner();
    let file_id = uuid::Uuid::from_u128(0x88);
    let copied_id = uuid::Uuid::from_u128(0x99);
    let file_path = format!("/file/{file_id}");

    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(file_path.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(png.clone()))
        .expect(1)
        .mount(&storage)
        .await;
    Mock::given(method("PUT"))
        .and(path("/internal/file"))
        .and(header("x-internal-macro-user-id", "macro|user@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": copied_id.to_string(),
            "upload_url": format!("{}/upload-copy", storage.uri()),
            "file_location": format!("{}/file/{copied_id}", storage.uri()),
        })))
        .expect(1)
        .mount(&storage)
        .await;
    Mock::given(method("PUT"))
        .and(path("/upload-copy"))
        .and(header("content-type", "image/png"))
        .and(body_bytes(png))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&storage)
        .await;
    let images = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), storage.uri()),
        "http://127.0.0.1:9",
    )
    .unwrap();
    let stored_id = images
        .copy_uploaded_image("macro|user@example.com", file_id, "image/png")
        .await
        .unwrap();
    assert_eq!(stored_id, copied_id);
    assert_ne!(stored_id, file_id);

    for body in [
        b"<html>not an image</html>".to_vec(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
        b"\x89PNG\r\n\x1a\n".to_vec(),
        Vec::new(),
        vec![0; 2 * 1024 * 1024 + 1],
    ] {
        let storage = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(file_path.as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .expect(1)
            .mount(&storage)
            .await;
        let images = StaticCompanyLogoImages::new(
            StaticFileServiceClient::new("test-key".into(), storage.uri()),
            "http://127.0.0.1:9",
        )
        .unwrap();
        assert!(matches!(
            images
                .copy_uploaded_image("macro|user@example.com", file_id, "image/png")
                .await,
            Err(crm_core::model::CrmError::InvalidRequest(_))
        ));
        let writes: Vec<_> = storage
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|req| req.method == wiremock::http::Method::PUT)
            .collect();
        assert!(writes.is_empty());
    }

    // Missing S3 bytes (e.g. a reserved file never uploaded) are rejected as unavailable.
    let missing_storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(file_path.as_str()))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&missing_storage)
        .await;
    let missing_images = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), missing_storage.uri()),
        "http://127.0.0.1:9",
    )
    .unwrap();
    assert!(matches!(
        missing_images
            .copy_uploaded_image("macro|user@example.com", file_id, "image/png")
            .await,
        Err(crm_core::model::CrmError::InvalidRequest(_))
    ));
}

#[cfg(feature = "logo_images")]
#[tokio::test]
async fn logo_file_lookup_retries_transient_404_and_accepts_unconfirmed_metadata() {
    use crate::company_logo_images::StaticCompanyLogoImages;
    use crm_core::company_logo::CompanyLogoImages;
    use static_file_service_client::StaticFileServiceClient;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    let file_id = uuid::Uuid::from_u128(0xaa);
    let metadata_path = format!("/internal/file/metadata/{file_id}");
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(metadata_path.as_str()))
        .respond_with(ResponseTemplate::new(404))
        .up_to_n_times(1)
        .expect(1)
        .mount(&storage)
        .await;
    Mock::given(method("GET"))
        .and(path(metadata_path.as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "file_id": file_id.to_string(),
            "file_name": "logo.png",
            "content_type": "image/png",
            "is_uploaded": false,
            "owner_id": "macro|user@example.com",
            "last_accessed": "2026-12-08T00:00:00Z",
            "s3_key": format!("file/{file_id}"),
        })))
        .expect(1)
        .mount(&storage)
        .await;

    let images = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), storage.uri()),
        "http://127.0.0.1:9",
    )
    .unwrap();
    let file = images
        .file(file_id)
        .await
        .unwrap()
        .expect("retried metadata");
    assert_eq!(file.owner_id, "macro|user@example.com");
    assert_eq!(file.content_type, "image/png");
}
