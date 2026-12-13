use super::*;

#[tokio::test]
async fn pages_that_sell_or_park_their_own_domain_resolve_no_name() {
    for site_name in [
        "Examplebroker | This domain is for sale, make an offer",
        "Buy this expired domain | Examplereg",
        "Premium Domain | Examplebroker",
        "Premium real estate domain | Examplebroker",
        "Premium Domain Available for Acquisition | Examplebroker",
        "For sale domain | Examplebroker",
        "Domain for sale | Examplebroker",
        "Buy northwind.example | Examplereg",
        "northwind.example is for sale - Premium Domain",
        "DOMAIN FOR SALE",
        "This domain may be for sale",
        "Premium Domain Name for Sale | Examplebroker",
        "Bid on the domain northwind.example now | Examplebid",
        "Der Domainname northwind.example steht zum Verkauf",
        "Ce nom de domaine est à vendre",
        "Deze domeinnaam is te koop",
        "Parked at Examplehost",
        "northwind.example is a parked domain with Examplereg",
        "This domain name is parked",
        "Northwind.example | For Sale",
        "For Sale: Northwind.example",
        "northwind.example is available for purchase",
        "Get this domain | Examplebroker",
        "Make an offer on northwind.example",
        "Inquire about this domain | Examplebroker",
        "Diese Domain kaufen",
        "Domain for-sale | Examplebroker",
        "Ce nom de domaine est peut-être à vendre",
        "Este dominio puede estar a la venta",
        "Diese Domain steht eventuell zum Verkauf",
        "Ce domaine est à vendre",
        "Dit domein is te koop",
        "Deze domeinnaam staat te koop",
        "Dit domein is mogelijk te koop",
    ] {
        assert_eq!(
            resolve_name(
                "northwind.example",
                "https://northwind.example",
                &[("property:og:site_name", site_name)],
            )
            .await,
            None,
            "site name {site_name:?}",
        );
    }
}

#[tokio::test]
async fn wordpress_default_names_and_taglines_fall_back_like_a_missing_site_name() {
    for site_name in [
        "WordPress – Un site utilisant WordPress",
        "My WordPress Blog",
        "Just another WordPress site",
        "A WordPress Site",
        "Un site utilisant WordPress",
        "Eine weitere WordPress-Website",
        "Otro sitio realizado con WordPress",
        "Un nuovo sito targato WordPress",
        "Só mais um site WordPress",
        "Just another WordPress weblog",
        "Kolejna witryna oparta na WordPressie",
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
    for title in ["My Blog – My WordPress Blog"] {
        assert_eq!(
            resolve_name(
                "northwind.example",
                "https://northwind.example",
                &[("title", title)],
            )
            .await,
            None,
            "title {title:?}",
        );
    }
}

#[tokio::test]
async fn a_platform_keeps_its_name_on_its_own_home_page_a_redirect_reached() {
    for final_url in ["https://www.squarespace.com/", "https://squarespace.com"] {
        assert_eq!(
            resolve_name(
                "nwspaces.example",
                "https://nwspaces.example",
                &[
                    (FINAL_URL_TAG, final_url),
                    ("property:og:site_name", "Squarespace"),
                    ("title", "Squarespace | Websites for everyone"),
                ],
            )
            .await,
            Some("Squarespace".into()),
            "served from {final_url}",
        );
    }
}

#[tokio::test]
async fn a_platform_profile_tenant_or_seller_page_keeps_refusing_the_platform_name() {
    for (domain, url, site_name, title, final_url, expected) in [
        (
            "nwspaces.example",
            "https://nwspaces.example",
            "Squarespace",
            "Northwind Workspace | Desks and offices",
            "https://www.squarespace.com/templates",
            Some("Northwind Workspace"),
        ),
        (
            "nwspaces.example",
            "https://nwspaces.example",
            "Squarespace",
            "Northwind Workspace | Desks and offices",
            "https://support.squarespace.com/",
            Some("Northwind Workspace"),
        ),
        (
            "nwspaces.example",
            "https://nwspaces.example",
            "Squarespace",
            "Northwind Workspace | Desks and offices",
            "https://nwspaces.example/",
            Some("Northwind Workspace"),
        ),
        (
            "northwind.squarespace.com",
            "https://northwind.squarespace.com",
            "Squarespace",
            "Northwind Workspace | Desks and offices",
            "https://www.squarespace.com/",
            Some("Northwind Workspace"),
        ),
        (
            "nwdesign.example",
            "https://nwdesign.example",
            "Behance",
            "Northwind Design | Behance",
            "https://www.behance.net/northwind",
            Some("Northwind Design"),
        ),
        (
            "nwspaces.example",
            "https://nwspaces.example",
            "Squarespace",
            "Northwind Workspace | Desks and offices",
            "https://www.squarespace.com/en-gb/",
            Some("Northwind Workspace"),
        ),
        (
            "nwlabs.example",
            "https://nwlabs.example",
            "GitHub",
            "Northwind Labs | Developer tools",
            "https://github.com/nw",
            Some("Northwind Labs"),
        ),
        (
            "nwlabs.example",
            "https://nwlabs.example",
            "GitHub",
            "Northwind Labs | Developer tools",
            "https://github.com/nw-io",
            Some("Northwind Labs"),
        ),
        (
            "northwind.github.io",
            "https://northwind.github.io",
            "GitHub",
            "Northwind Labs | Developer tools",
            "https://github.com/",
            Some("Northwind Labs"),
        ),
        (
            "northwind.wixsite.com",
            "https://northwind.wixsite.com",
            "Wix",
            "Northwind Workspace | Desks and offices",
            "https://www.wix.com/",
            Some("Northwind Workspace"),
        ),
        (
            "nwcoffee.example",
            "https://nwcoffee.example",
            "Medium",
            "Medium Roast Coffee | Beans and brewing",
            "https://mediumroast.example/",
            Some("Medium Roast Coffee"),
        ),
        (
            "lapsed.example",
            "https://lapsed.example",
            "GoDaddy",
            "",
            "https://www.godaddy.com/?domain=lapsed.example",
            None,
        ),
        (
            "lapsed.example",
            "https://lapsed.example",
            "Squarespace",
            "",
            "https://www.squarespace.com/?domain=lapsed.example",
            None,
        ),
        (
            "www.lapsed.example",
            "https://www.lapsed.example",
            "Squarespace",
            "",
            "https://www.squarespace.com/?domain=lapsed.example",
            None,
        ),
    ] {
        let tags: Vec<(&str, &str)> = [
            (FINAL_URL_TAG, final_url),
            ("property:og:site_name", site_name),
            ("title", title),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect();
        assert_eq!(
            resolve_name(domain, url, &tags).await.as_deref(),
            expected,
            "{domain}: {site_name:?} served from {final_url:?}",
        );
    }
}

#[tokio::test]
async fn real_names_that_mention_a_sale_parking_or_wordpress_keep_their_names() {
    for (domain, url, site_name, title, final_url, expected) in [
        (
            "northwindrealty.example",
            "https://northwindrealty.example",
            "",
            "Homes for Sale | Northwind Realty",
            "",
            Some("Northwind Realty"),
        ),
        (
            "contoso.example",
            "https://contoso.example",
            "Contoso — Premium Domains for Sale",
            "",
            "",
            Some("Contoso"),
        ),
        (
            "fabrikam.example",
            "https://fabrikam.example",
            "Fabrikam Domain Brokers",
            "",
            "",
            Some("Fabrikam Domain Brokers"),
        ),
        (
            "nwmotors.example",
            "https://nwmotors.example",
            "Northwind Motors - Cars for sale",
            "",
            "",
            Some("Northwind Motors"),
        ),
        (
            "parkedpier.example",
            "https://parkedpier.example",
            "Parked at the Pier",
            "",
            "",
            Some("Parked at the Pier"),
        ),
        (
            "vastgoed.example",
            "https://vastgoed.example",
            "Vastgoed te koop en te huur",
            "",
            "",
            Some("Vastgoed te koop en te huur"),
        ),
        (
            "wpexperts.example",
            "https://wpexperts.example",
            "WordPress Experts Berlin",
            "",
            "",
            Some("WordPress Experts Berlin"),
        ),
        (
            "northwind.example",
            "https://northwind.example",
            "",
            "Northwind Dental – Just another WordPress site",
            "",
            Some("Northwind Dental"),
        ),
        (
            "cedresnord.example",
            "https://cedresnord.example",
            "",
            "Haie de cèdre à vendre | Cèdres Nord",
            "",
            Some("Cèdres Nord"),
        ),
        (
            "nwhomes.example",
            "https://nwhomes.example",
            "Northwind Homes",
            "Northwind Homes | Houses for sale in Northwind",
            "",
            Some("Northwind Homes"),
        ),
        (
            "justanother.example",
            "https://justanother.example",
            "Just Another Agency",
            "",
            "",
            Some("Just Another Agency"),
        ),
        (
            "nwimmo.example",
            "https://nwimmo.example",
            "Northwind Immobilier | Domaine à vendre en Provence",
            "",
            "",
            Some("Northwind Immobilier"),
        ),
        (
            "fabrikam.example",
            "https://fabrikam.example",
            "Fabrikam - Parked Domain Monetization",
            "",
            "",
            Some("Fabrikam"),
        ),
        (
            "parkedonmain.example",
            "https://parkedonmain.example",
            "Parked on Main",
            "",
            "",
            Some("Parked on Main"),
        ),
        (
            "nwbar.example",
            "https://nwbar.example",
            "Parked on Main",
            "",
            "",
            Some("Parked on Main"),
        ),
        (
            "contoso.example",
            "https://contoso.example",
            "Contoso - Buy the domain name you need",
            "",
            "",
            Some("Contoso"),
        ),
        (
            "nwrealty.example",
            "https://nwrealty.example",
            "Homes for Sale, NWRealty.example",
            "",
            "",
            Some("Homes for Sale, NWRealty.example"),
        ),
        (
            "domeinnorthwind.example",
            "https://domeinnorthwind.example",
            "Domein Northwind | Wijnhoeve te koop",
            "",
            "",
            Some("Domein Northwind"),
        ),
        (
            "northwind.example",
            "https://northwind.example",
            "Northwind Hosting – Domain kaufen",
            "",
            "",
            Some("Northwind Hosting"),
        ),
        (
            "northwindmotors.example",
            "https://northwindmotors.example",
            "Inventory | For Sale | NorthwindMotors.example",
            "",
            "",
            Some("NorthwindMotors.example"),
        ),
        (
            "nwimmo.example",
            "https://nwimmo.example",
            "Le domaine est à vendre | Northwind Immobilier",
            "",
            "",
            Some("Northwind Immobilier"),
        ),
        (
            "nwwine.example",
            "https://nwwine.example",
            "Ce domaine viticole est à vendre | Northwind Wines",
            "",
            "",
            Some("Northwind Wines"),
        ),
    ] {
        let tags: Vec<(&str, &str)> = [
            (FINAL_URL_TAG, final_url),
            ("property:og:site_name", site_name),
            ("title", title),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect();
        assert_eq!(
            resolve_name(domain, url, &tags).await.as_deref(),
            expected,
            "{domain}: {site_name:?} served from {final_url:?}",
        );
    }
}
