use super::*;
use unfurl_core::models::{GetUnfurlResponse, UnfurlErr};

mod sale_pages_defaults_and_platform_homes;
mod separators_menus_and_page_text;

struct WebsiteMetadata {
    expected_url: &'static str,
    tags: HashMap<String, String>,
}

impl WebsiteMetadata {
    fn new(expected_url: &'static str, entries: &[(&str, &str)]) -> Self {
        let tags = entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();

        Self { expected_url, tags }
    }
}

impl UnfurlService for WebsiteMetadata {
    async fn unfurl(&self, url: &str) -> Result<GetUnfurlResponse, UnfurlErr> {
        let tags = self.meta_tags(url).await?;
        Ok(GetUnfurlResponse::new(url, &tags))
    }

    async fn meta_tags(&self, url: &str) -> Result<HashMap<String, String>, UnfurlErr> {
        assert_eq!(url, self.expected_url);
        Ok(self.tags.clone())
    }
}

async fn resolve_name(
    domain: &'static str,
    url: &'static str,
    entries: &[(&str, &str)],
) -> Option<String> {
    let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(url, entries)));
    let DomainResolution::Resolved(metadata) = resolver.resolve(domain).await else {
        panic!("website metadata should resolve the company");
    };

    metadata.name
}

#[tokio::test]
async fn homepage_metadata_supplies_company_name_description_and_icon() {
    let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
        "https://example.com",
        &[
            ("title", "  Example  "),
            ("property:og:description", "Example description"),
            ("favicon", "https://example.com/icon.png"),
        ],
    )));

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
async fn description_html_codes_are_decoded_once_and_whitespace_collapsed() {
    let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
        "https://example.com",
        &[
            ("title", "Example"),
            (
                "property:og:description",
                "  Websites &amp; automation&nbsp;for &lt;small&gt; teams &amp;amp; more ",
            ),
        ],
    )));

    let DomainResolution::Resolved(metadata) = resolver.resolve("example.com").await else {
        panic!("website metadata should resolve the company");
    };
    assert_eq!(
        metadata.description.as_deref(),
        Some("Websites & automation for <small> teams &amp; more")
    );
}

#[tokio::test]
async fn description_of_only_whitespace_codes_is_absent() {
    let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
        "https://example.com",
        &[
            ("title", "Example"),
            ("property:og:description", "&nbsp; &nbsp;"),
        ],
    )));

    let DomainResolution::Resolved(metadata) = resolver.resolve("example.com").await else {
        panic!("website metadata should resolve the company");
    };
    assert_eq!(metadata.description, None);
}

#[tokio::test]
async fn site_name_signals_take_precedence_over_page_titles_and_slogans() {
    assert_eq!(
        resolve_name(
            "northwind.example",
            "https://northwind.example",
            &[
                ("property:og:title", "Software for teams, not paperwork"),
                ("property:og:site_name", "  Northwind  "),
                ("title", "Welcome | Northwind — Official Website"),
            ],
        )
        .await,
        Some("Northwind".into()),
    );

    assert_eq!(
        resolve_name(
            "acme.example",
            "https://acme.example",
            &[
                ("property:og:title", "Welcome | Acme..."),
                ("name:application-name", "Acme"),
            ],
        )
        .await,
        Some("Acme".into()),
    );

    assert_eq!(
        resolve_name(
            "acme.example",
            "https://acme.example",
            &[
                ("property:og:site_name", "acme.example"),
                ("title", "Welcome | Acme"),
            ],
        )
        .await,
        Some("Acme".into()),
    );
}

#[tokio::test]
async fn page_titles_strip_boilerplate_separators_taglines_and_html_entities() {
    for (domain, url, raw_title, expected) in [
        (
            "acme.example",
            "https://acme.example",
            "Welcome | Acme",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Welcome | Acme...",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Welcome to Acme!",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Acme Official Website",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Acme - Official Website",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Acme: Official Site",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Welcome | Acme | acme.example",
            "Acme",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Acme.example | Official site | Widgets, tools & supplies",
            "Acme.example",
        ),
        (
            "acme.example",
            "https://acme.example",
            "Welcome | Acme - Enterprise Cloud Platform",
            "Acme",
        ),
        (
            "acme.co.uk",
            "https://acme.co.uk",
            "Home - The Acme Group Limited",
            "The Acme Group Limited",
        ),
        (
            "acme.ne.jp",
            "https://acme.ne.jp",
            "Industrial robotics and automation | Acme Robotics",
            "Acme Robotics",
        ),
        (
            "nwmail.example",
            "https://nwmail.example",
            "NorthMail | Open source anonymous email service",
            "NorthMail",
        ),
        (
            "globexlabs.example",
            "https://globexlabs.example",
            "Globex Labs – Discover the potential of your workspace",
            "Globex Labs",
        ),
        (
            "acme.com.au",
            "https://acme.com.au",
            "Acme Group – Building modern tools for growing teams",
            "Acme Group",
        ),
        (
            "contoso.example",
            "https://contoso.example",
            "Contoso Studio: Trusted Growth & Design Agency for SaaS",
            "Contoso Studio",
        ),
        (
            "fabrikam.example",
            "https://fabrikam.example",
            "Fabrikam — Coming soon",
            "Fabrikam",
        ),
        (
            "woodgrove.example",
            "https://woodgrove.example",
            "Woodgrove Works — One roof. Many trades.",
            "Woodgrove Works",
        ),
        (
            "litwaremed.example",
            "https://litwaremed.example",
            "Intelligent drug development | Litware Medicines",
            "Litware Medicines",
        ),
        (
            "tailspinerp.example",
            "https://tailspinerp.example",
            "Enterprise ERP Implementation & Consulting Partner | Tailspin Cloud",
            "Tailspin Cloud",
        ),
        (
            "initech.example",
            "https://initech.example",
            "Web Design and Software Development Agency | Initech",
            "Initech",
        ),
        (
            "proseware.example",
            "https://proseware.example",
            "Proseware | Websites &amp; automation for small teams",
            "Proseware",
        ),
        (
            "trey.example",
            "https://trey.example",
            "TREY · Revenue and B2B Operations Studio",
            "TREY",
        ),
        (
            "northwind.example",
            "https://northwind.example",
            "Northwind &amp; Company, Inc. | Global Management Consulting",
            "Northwind & Company, Inc.",
        ),
        (
            "jpnw.example",
            "https://jpnw.example",
            "J.P. Northwind | Global Financial Services",
            "J.P. Northwind",
        ),
        (
            "cllp.example",
            "https://cllp.example",
            "Contoso, LLP | Commercial Legal Practice",
            "Contoso, LLP",
        ),
        (
            "globex-corp.example",
            "https://globex-corp.example",
            "Globex-Corp",
            "Globex-Corp",
        ),
    ] {
        assert_eq!(
            resolve_name(domain, url, &[("title", raw_title)]).await,
            Some(expected.into()),
            "unexpected name for {domain} ({raw_title:?})",
        );
    }

    assert_eq!(
        resolve_name(
            "example.org",
            "https://example.org",
            &[
                ("property:og:title", "Software for teams, not paperwork"),
                ("title", "Software for teams, not paperwork — ExampleOrg"),
            ],
        )
        .await,
        Some("ExampleOrg".into()),
    );

    assert_eq!(
        resolve_name(
            "nwshipping.example",
            "https://nwshipping.example",
            &[("property:og:site_name", "A.B. Northwind - Freight")],
        )
        .await,
        Some("A.B. Northwind - Freight".into()),
    );
}

#[tokio::test]
async fn successful_empty_or_boilerplate_pages_do_not_turn_into_company_names() {
    for entries in [
        &[][..],
        &[("title", "https://example.com")][..],
        &[("title", "  https://example.com/  ")][..],
        &[("title", "example.com")][..],
        &[("title", "www.example.com")][..],
        &[("title", "example.com | A new way of working")][..],
        &[("title", "example.com - Enterprise Cloud Platform")][..],
        &[("title", "Software for people, not paperwork")][..],
        &[("title", "  ")][..],
        &[("title", "Welcome!")][..],
        &[("title", "Welcome | Home")][..],
        &[("title", "Coming Soon")][..],
        &[("title", "Just a moment...")][..],
        &[("title", "Attention Required! | Gateway")][..],
        &[("title", "404 Not Found")][..],
        &[("title", "404 Not Found | example.com")][..],
        &[("title", "403 Forbidden | example.com")][..],
        &[("title", "Domain Parked | example.com")][..],
        &[("title", "example.com is for sale")][..],
    ] {
        let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
            "https://example.com",
            entries,
        )));
        let DomainResolution::Resolved(metadata) = resolver.resolve("example.com").await else {
            panic!("a successful page without usable metadata is a resolved negative-cache entry");
        };
        assert_eq!(*metadata, DomainMetadata::default(), "entries: {entries:?}");
    }
}

#[tokio::test]
async fn site_names_that_name_something_else_fall_back_like_a_missing_site_name() {
    for site_name in [
        "Default",
        "null",
        "My WordPress",
        "mysite",
        "My Blog",
        "My Blog My Blog",
        "Accueil",
        "Startseite",
        "Behance",
        "Carrd",
        "Squarespace",
        "Namecheap",
        "Sedo.com",
        "Wix.com",
        "Porkbun",
        "Dynadot.com",
        "index.html",
        "cPanel 110.0.17",
        "slider next arrow",
        "Scroll down",
        "Close icon",
        "cookiemanager",
        "arrows_shape",
        "search box svg icon",
        "Reset button",
        "Back to top",
        "Skip to content",
        "Toggle menu",
        "Cookie Consent",
        "DirectAdmin v1.65",
        "Follow us on LinkedIn",
        "Find us on Facebook",
    ] {
        assert_eq!(
            resolve_name(
                "northwind.example",
                "https://northwind.example",
                &[
                    ("property:og:site_name", site_name),
                    ("title", "Northwind Dental | Family dentistry"),
                ],
            )
            .await,
            Some("Northwind Dental".into()),
            "site name {site_name:?}",
        );
    }

    assert_eq!(
        resolve_name(
            "nwd.example",
            "https://nwd.example",
            &[(
                "property:og:site_name",
                "Northwind Dental - Find us on Facebook"
            )],
        )
        .await,
        Some("Northwind Dental".into()),
    );

    assert_eq!(
        resolve_name(
            "northwind.squarespace.com",
            "https://northwind.squarespace.com",
            &[
                ("property:og:site_name", "Squarespace"),
                ("title", "Northwind Workspace | Desks and offices"),
            ],
        )
        .await,
        Some("Northwind Workspace".into()),
    );
}

#[tokio::test]
async fn parked_default_and_spam_pages_resolve_no_name() {
    for title in [
        "Index of /",
        "Account Suspended",
        "Domain Default page",
        "Placeholder - Examplehost",
        "Site ready",
        "Update your browser",
        "Domain registered at Examplereg",
        "HugeDomains.com - Claim your brand!",
        "This domain has expired",
        "Top Non GamStop Casinos 2026",
        "non gamstop casnios",
        "Best Non-GamStop Casinos UK",
        "Casinos not on GamStop | Top picks",
        "Casino Sites Without GamStop",
        "NonGamstopSlots.net",
        "Welcome to nginx!",
        "Apache2 Ubuntu Default Page: It works",
        "Suspended Domain",
    ] {
        assert_eq!(
            resolve_name(
                "example.com",
                "https://example.com",
                &[("property:og:site_name", title)],
            )
            .await,
            None,
            "site name {title:?}",
        );
    }
}

#[tokio::test]
async fn real_names_that_resemble_refused_ones_keep_their_names() {
    for (domain, site_name) in [
        ("dltd.example", "Default Ltd"),
        ("default.example", "Default"),
        ("hem.example", "Hem"),
        ("wordpress.example", "WordPress"),
        ("cl.example", "Cargo Logistics"),
        ("tahiti-tours.example", "Bora Bora"),
        ("newyorknewyork.example", "New York New York"),
        ("oneone.example", "One : One"),
        ("fabrikamcasino.example", "Fabrikam Casino"),
        ("nonstop.example", "Nonstop Casino"),
        ("cookiecraft.example", "Cookie Craft Bakery"),
        ("nwfreight.example", "Black Arrow"),
        ("joinus.example", "Join Us"),
        ("nwgames.example", "Non GameStop Games"),
        ("cookieyes.example", "CookieYes"),
        ("nwvet.example", "Contoso.com"),
        ("nwvet.example", "contoso.com"),
    ] {
        let url = format!("https://{domain}");
        let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
            url.leak(),
            &[("property:og:site_name", site_name)],
        )));
        let DomainResolution::Resolved(metadata) = resolver.resolve(domain).await else {
            panic!("website metadata should resolve the company");
        };
        assert_eq!(metadata.name.as_deref(), Some(site_name), "{domain}");
    }

    for (domain, site_name, expected) in [
        (
            "placeholder.example",
            "Placeholder | Venture Capital",
            "Placeholder",
        ),
        (
            "newyorknewyork.example",
            "New York New York Home",
            "New York New York",
        ),
    ] {
        let url = format!("https://{domain}");
        let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(WebsiteMetadata::new(
            url.leak(),
            &[("property:og:site_name", site_name)],
        )));
        let DomainResolution::Resolved(metadata) = resolver.resolve(domain).await else {
            panic!("website metadata should resolve the company");
        };
        assert_eq!(metadata.name.as_deref(), Some(expected), "{domain}");
    }
}

#[tokio::test]
async fn a_name_said_twice_is_said_once() {
    for site_name in [
        "Harbor Tours - Harbor Tours",
        "Harbor Tours: Harbor Tours",
        "Harbor Tours Harbor Tours",
        "Harbor Tours Harbor Tours Home",
    ] {
        assert_eq!(
            resolve_name(
                "harbortours.example",
                "https://harbortours.example",
                &[("property:og:site_name", site_name)],
            )
            .await,
            Some("Harbor Tours".into()),
            "site name {site_name:?}",
        );
    }
}

struct UnavailableWebsite;

impl UnfurlService for UnavailableWebsite {
    async fn unfurl(&self, _url: &str) -> Result<GetUnfurlResponse, UnfurlErr> {
        Err(UnfurlErr::Fetch(anyhow::anyhow!("website unavailable")))
    }

    async fn meta_tags(&self, _url: &str) -> Result<HashMap<String, String>, UnfurlErr> {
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
const PROXY_KEY: &str = "test-proxy-key";

#[cfg(feature = "logo_images")]
#[tokio::test]
async fn company_logo_import_uses_the_image_proxy_and_copies_bytes_under_the_callers_ownership() {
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
        .and(header("x-internal-auth-key", PROXY_KEY))
        .and(header("x-internal-macro-user-id", "macro|user@example.com"))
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
        PROXY_KEY,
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
            PROXY_KEY,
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
            PROXY_KEY,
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
        PROXY_KEY,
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
async fn company_logo_import_reports_a_refused_proxy_credential_as_a_server_fault() {
    use crate::company_logo_images::StaticCompanyLogoImages;
    use crm_core::company_logo::CompanyLogoImages;
    use static_file_service_client::StaticFileServiceClient;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{method, path},
    };

    let proxy = MockServer::start().await;
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/proxy"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&proxy)
        .await;
    let images = StaticCompanyLogoImages::new(
        StaticFileServiceClient::new("test-key".into(), storage.uri()),
        &proxy.uri(),
        PROXY_KEY,
    )
    .unwrap();
    assert!(matches!(
        images
            .copy_public_image("macro|user@example.com", "https://example.com/logo.png")
            .await,
        Err(crm_core::model::CrmError::StorageLayerError(_))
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
        PROXY_KEY,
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
            PROXY_KEY,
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
        PROXY_KEY,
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
        PROXY_KEY,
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

#[test]
fn stored_names_are_refused_only_when_no_part_is_a_company_name() {
    for refused in [
        "Index of /",
        "Default",
        "Home",
        "Accueil",
        "Welcome to nginx!",
        "Squarespace",
    ] {
        assert!(
            refuses_company_name("northwind.example", refused),
            "{refused}"
        );
    }
    assert!(refuses_company_name(
        "northwind.squarespace.com",
        "Squarespace"
    ));
    for (domain, kept) in [
        ("northwind.example", "Northwind Dental"),
        ("northwind.example", "Northwind Dental | Home"),
        ("northwind.example", "Welcome to Northwind"),
        ("northwind.example", "Default Ltd"),
        ("default.example", "Default"),
        ("squarespace.example", "Squarespace"),
        ("portal.example", "Portal"),
        ("portal.example", "Portal Inc"),
        ("justamoment.example", "Just a moment"),
    ] {
        assert!(!refuses_company_name(domain, kept), "{kept} on {domain}");
    }
}
