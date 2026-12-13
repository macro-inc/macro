use super::*;

/// The page title every site name below falls back to: a name no cut or trim
/// of the site names can produce, so a refusal never passes for a cut.
const FALLBACK_TITLE: &str = "Fallback Clinic | Family dentistry";
const FALLBACK: &str = "Fallback Clinic";

async fn site_name_on(domain: &'static str, site_name: &str) -> Option<String> {
    let url: &'static str = Box::leak(format!("https://{domain}").into_boxed_str());
    resolve_name(
        domain,
        url,
        &[
            ("property:og:site_name", site_name),
            ("title", FALLBACK_TITLE),
        ],
    )
    .await
}

/// Every `(domain, site name, expected name)` case that resolves to something
/// else, listed together.
async fn assert_site_names(cases: &[(&'static str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (domain, site_name, expected) in cases {
        let name = site_name_on(domain, site_name).await;
        if name.as_deref() != Some(*expected) {
            wrong.push(format!(
                "{site_name:?} on {domain} resolved to {name:?}, not {expected:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

async fn assert_northwind_site_names(cases: &[(&str, &str)]) {
    let cases: Vec<(&'static str, &str, &str)> = cases
        .iter()
        .map(|(site_name, expected)| ("northwind.example", *site_name, *expected))
        .collect();
    assert_site_names(&cases).await;
}

async fn assert_northwind_falls_back(site_names: &[&str]) {
    let cases: Vec<(&str, &str)> = site_names
        .iter()
        .map(|site_name| (*site_name, FALLBACK))
        .collect();
    assert_northwind_site_names(&cases).await;
}

async fn assert_kept_whole(cases: &[(&'static str, &str)]) {
    let cases: Vec<(&'static str, &str, &str)> = cases
        .iter()
        .map(|(domain, site_name)| (*domain, *site_name, *site_name))
        .collect();
    assert_site_names(&cases).await;
}

#[tokio::test]
async fn a_separator_left_at_either_end_of_a_name_is_trimmed() {
    let site_names = [
        "Northwind Dental -",
        "- Northwind Dental",
        "Northwind Dental-",
        "Northwind Dental |",
        "| Northwind Dental",
        "Northwind Dental ｜",
        "Northwind Dental –",
        "– Northwind Dental",
        "Northwind Dental —",
        "Northwind Dental :",
        "Northwind Dental ::",
        ":: Northwind Dental ::",
        "Northwind Dental ·",
        "• Northwind Dental",
        "Northwind Dental ,",
        "Northwind Dental /",
        "Northwind Dental //",
        "Northwind Dental »",
        "« Northwind Dental",
        "Northwind Dental ›",
        "‹ Northwind Dental",
        "~ Northwind Dental ~",
    ];
    let cases: Vec<(&str, &str)> = site_names
        .iter()
        .map(|site_name| (*site_name, "Northwind Dental"))
        .collect();
    assert_northwind_site_names(&cases).await;

    for title in [
        "Northwind Dental - ",
        "Northwind Dental | ",
        " | Northwind Dental",
        "Northwind Dental — Family dentistry —",
    ] {
        let name = resolve_name(
            "northwind.example",
            "https://northwind.example",
            &[("title", title)],
        )
        .await;
        assert_eq!(name, Some("Northwind Dental".into()), "title: {title}");
    }
}

#[tokio::test]
async fn guillemets_around_a_name_stay() {
    assert_northwind_site_names(&[
        ("«Northwind» Dental", "«Northwind» Dental"),
        ("Northwind «Dental»", "Northwind «Dental»"),
        ("«Northwind» -", "«Northwind»"),
    ])
    .await;
}

#[tokio::test]
async fn menu_and_navigation_words_fall_back_like_a_missing_site_name() {
    assert_northwind_falls_back(&[
        "Search",
        "Menu",
        "Main Menu",
        "Calendar",
        "Navigation",
        "Filter options",
        "Shopping cart",
        "Report abuse",
        "Main website",
        "Please wait",
        "Suche",
        "Recherche",
        "Zoeken",
        "Inizio",
        "Menü",
    ])
    .await;
}

#[tokio::test]
async fn bot_checks_block_pages_and_host_placeholders_fall_back_like_a_missing_site_name() {
    assert_northwind_falls_back(&[
        "reCAPTCHA",
        "Radware Captcha Page",
        "Client Challenge",
        "Checking your browser",
        "Verify you are human",
        "Bot Verification",
        "Pardon Our Interruption",
        "Radware Page",
        "Cloudflare Ray ID",
        "Cloudflare",
        "Sucuri WebSite Firewall",
        "Forbidden",
        "Request Blocked",
        "Hostinger",
        "Hosted By One.com",
        "Hosted on my-site.example",
        "IONOS",
        "Bluehost",
        "Business Website Template",
        "mywebsite",
        "Test",
    ])
    .await;
}

#[tokio::test]
async fn an_image_caption_is_cut_to_the_company_it_names_or_falls_back() {
    assert_northwind_site_names(&[
        ("Northwind Dental Logo", "Northwind Dental"),
        ("Northwind logo", "Northwind"),
        ("northwind_logo", "northwind"),
        ("Northwind Logo - Family Dentistry", "Northwind"),
        ("Contoso Press Logo", FALLBACK),
        ("facebook-f icon", FALLBACK),
        ("linkedin-in icon", FALLBACK),
        ("Logo", FALLBACK),
    ])
    .await;
}

#[tokio::test]
async fn gambling_spam_falls_back_like_a_missing_site_name() {
    assert_northwind_falls_back(&[
        "Slot Gacor Hari Ini",
        "Situs Togel Terpercaya",
        "Betting Sites CA",
        "Best Online Casinos 2026",
        "Judi Bola Online",
        "Poker88",
        "Slot88 Login",
        "Bet365 Bonus",
        "Best Sportsbook Sites",
        "Casino Poker Roulette",
        "Lucky Casino Reviews",
        "Contoso Casino Australia 2026",
        "Casino ohne OASIS",
        "Casino zonder CRUKS",
        "Casino utan spelpaus",
    ])
    .await;

    for title in [
        "Slot Gacor Hari Ini | Situs Resmi",
        "Betting Sites CA - Top Picks",
    ] {
        let name = resolve_name("example.com", "https://example.com", &[("title", title)]).await;
        assert_eq!(name, None, "title: {title}");
    }
}

#[tokio::test]
async fn a_maintenance_or_launch_notice_is_cut_to_the_company_it_names() {
    assert_northwind_site_names(&[
        ("Northwind Dental is under maintenance", "Northwind Dental"),
        (
            "Northwind Dental is currently under maintenance",
            "Northwind Dental",
        ),
        ("Northwind Dental website coming soon", "Northwind Dental"),
        (
            "Northwind Dental site is under construction",
            "Northwind Dental",
        ),
        ("Northwind Dental (coming soon)", "Northwind Dental"),
        ("Northwind Dental [Under Construction]", "Northwind Dental"),
        ("Northwind Web is under construction", "Northwind Web"),
        ("Maintenance Mode", FALLBACK),
        ("Website Under Maintenance", FALLBACK),
        ("Our new website is coming soon", FALLBACK),
        ("Northwind Dental hosted by Examplehost", "Northwind Dental"),
        (
            "Northwind Dental (hosted by Examplehost)",
            "Northwind Dental",
        ),
        (
            "Northwind Dental - hosted on examplehost.example",
            "Northwind Dental",
        ),
    ])
    .await;
}

#[tokio::test]
async fn a_sign_in_page_or_social_button_is_cut_to_the_company_it_names_or_falls_back() {
    assert_northwind_site_names(&[
        ("Webmail", FALLBACK),
        ("Roundcube Webmail", FALLBACK),
        ("Sign In App", FALLBACK),
        ("Staff Login", FALLBACK),
        ("Log In ‹ Northwind Dental", "Northwind Dental"),
        ("Sign in to Northwind", "Northwind"),
        ("Log In ‹ Contoso Press", FALLBACK),
        ("WhatsApp", FALLBACK),
        ("Twitter Search", FALLBACK),
        ("Northwind Facebook pagina", "Northwind"),
        ("Northwind Dental on Instagram", "Northwind Dental"),
        ("Northwind Facebook Login", "Northwind"),
        ("Contoso - Northwind Facebook page", "Northwind"),
        ("Contoso Facebook page", FALLBACK),
        ("Sign in to your Northwind account", "Northwind"),
        (
            "Log in to your Northwind Dental account",
            "Northwind Dental",
        ),
        ("Follow Northwind on Instagram", "Northwind"),
        ("Visit Northwind on Facebook", "Northwind"),
        ("Like Northwind on Facebook", "Northwind"),
        ("Sign-in to Northwind", "Northwind"),
        ("Log-In ‹ Northwind Dental", "Northwind Dental"),
        ("Northwind Dental Northwind Dental Logo", "Northwind Dental"),
    ])
    .await;
}

#[tokio::test]
async fn filler_words_the_domain_carries_do_not_keep_page_text() {
    assert_site_names(&[
        ("tourco.example", "Our new website is coming soon", FALLBACK),
        (
            "southernbakery.example",
            "The website is coming soon",
            FALLBACK,
        ),
        ("happyplants.example", "Sign In App", FALLBACK),
        ("lakeview.example", "Lake View Facebook", "Lake View"),
        ("staffingpros.example", "Staff Login", FALLBACK),
        ("customerfirst.example", "Customer Login", FALLBACK),
        ("securebank.example", "Secure Login", FALLBACK),
    ])
    .await;
}

#[tokio::test]
async fn a_cut_keeps_the_rest_of_the_name_as_it_is() {
    assert_site_names(&[
        ("contosomail.example", "Contoso Mail Login", "Contoso Mail"),
        (
            "northwind.example",
            "Northwind Web Design Login",
            "Northwind Web Design",
        ),
        (
            "friendsoftheearth.example",
            "Friends of the Earth Members Login",
            "Friends of the Earth",
        ),
        (
            "lakeviewresort.example",
            "Lake View Resort Facebook",
            "Lake View Resort",
        ),
        (
            "cafedelapaix.example",
            "Café de la Paix Facebook page",
            "Café de la Paix",
        ),
        ("smithjones.example", "Smith & Jones Login", "Smith & Jones"),
        (
            "smithjones.example",
            "Smith & Jones on Facebook",
            "Smith & Jones",
        ),
        (
            "northwind.example",
            "The Northwind Group Login",
            "The Northwind Group",
        ),
        (
            "northwind.example",
            "Student Housing Northwind Login",
            "Student Housing Northwind",
        ),
        (
            "securestorage.example",
            "Secure Storage Login",
            "Secure Storage",
        ),
        ("partnerbank.example", "Partner Bank Login", "Partner Bank"),
        ("herelabs.example", "Here Labs Login", "Here Labs"),
        ("likeminds.example", "Like Minds on Facebook", "Like Minds"),
        (
            "visitnorthwind.example",
            "Visit Northwind on Facebook",
            "Visit Northwind",
        ),
        (
            "northwindsearch.example",
            "Northwind Search Login",
            "Northwind Search",
        ),
        (
            "northwindportal.example",
            "Northwind Portal Login",
            "Northwind Portal",
        ),
        (
            "northwindstaffing.example",
            "Northwind Staff Login",
            "Northwind Staff",
        ),
    ])
    .await;
}

#[tokio::test]
async fn real_names_that_resemble_these_kinds_keep_their_names() {
    assert_kept_whole(&[
        ("northwind.example", "Judi Smith Photography"),
        ("northwind.example", "Bandar Seri Begawan Tours"),
        ("northwind.example", "Toto Ristorante"),
        ("northwind.example", "Baccarat Crystal Boutique"),
        ("northwind.example", "Telegram Printing"),
        ("northwind.example", "Northwind Threads"),
        ("northwind.example", "Ghosted By Design"),
        ("nwrc.example", "Northwind Resort & Casino"),
        ("css.example", "Contoso Slot Cars"),
        ("tss.example", "Time-Slot Scheduling"),
        ("jfm.example", "Jackpot Food Mart"),
        ("pfp.example", "Poker Face Productions"),
        ("ocs.example", "OmegaCorp Solutions"),
        ("mcs.example", "Megacore Systems"),
        ("fi.example", "Fashion Icon"),
        ("los.example", "Log-On Systems"),
        ("gns.example", "Global Network Solutions"),
        ("hbd.example", "Hosted By Design"),
        ("hwle.example", "Hosted With Love Events"),
        ("auc.example", "Always Under Construction LLC"),
        ("nwe.example", "Northwind Events hosted online"),
        ("csc.example", "Contoso Slot Cars UK"),
        ("jc.example", "Jackpot Candles.com"),
        ("nscra.example", "Slot Car Nationals 2026"),
        ("npc.example", "Northwind Poker & Casino Club"),
        ("fs.example", "Fotogel Studio"),
        ("smp.example", "Hosted by St. Mary Parish"),
        ("hwl.example", "Weddings Hosted With Love"),
        ("ngc.example", "Northwind Casino, Online Reservations"),
        ("tsc.example", "Top Slot Cars"),
        ("nrc.example", "Northwind Casino 2010 Ltd"),
        ("orga.example", "Online Gambling Regulation Authority"),
    ])
    .await;

    for (domain, title, expected) in [
        (
            "nwh.example",
            "NWH Hotel | Rooms, Dining & Casino",
            "NWH Hotel",
        ),
        (
            "nwa.example",
            "Northwind Arcade | Slot Cars & Pinball",
            "Northwind Arcade",
        ),
        (
            "jfm.example",
            "Jackpot Food Mart | Free coffee with every fill-up",
            "Jackpot Food Mart",
        ),
        (
            "nwrc.example",
            "Northwind Resort & Casino | Best rates guaranteed",
            "Northwind Resort & Casino",
        ),
        (
            "nwrc.example",
            "Northwind Resort & Casino - Gold Coast, Australia",
            "Northwind Resort & Casino",
        ),
        (
            "nwh.example",
            "Northwind Casino Hotel | Rooms from 99, best price",
            "Northwind Casino Hotel",
        ),
        (
            "nh-group.example",
            "Northwind Hotel | Dining, Casino, Online Booking",
            "Northwind Hotel",
        ),
    ] {
        let url: &'static str = Box::leak(format!("https://{domain}").into_boxed_str());
        let name = resolve_name(domain, url, &[("title", title)]).await;
        assert_eq!(name.as_deref(), Some(expected), "title: {title}");
    }
}

#[tokio::test]
async fn a_domain_that_spells_the_word_keeps_it() {
    assert_kept_whole(&[
        ("search.example", "Search"),
        ("menu.example", "Menu"),
        ("calendar.example", "Calendar"),
        ("recaptcha.example", "reCAPTCHA"),
        ("radware.example", "Radware"),
        ("hostinger.example", "Hostinger"),
        ("test.example", "Test"),
        ("fabrikamlogo.example", "Fabrikam Logo"),
        ("northwind-logos.example", "Northwind Logo"),
        ("fabrikambetting.example", "Fabrikam Betting"),
        ("contosocasino.example", "Contoso Casino"),
        ("whatsapp.example", "WhatsApp"),
        ("webmail.example", "Webmail"),
        ("maintenancemode.example", "Maintenance Mode"),
        ("twitter.example", "Y (formerly Twitter)"),
        ("linkedin.example", "LinkedIn Sales Navigator"),
        ("logon.example", "Log-On Systems"),
    ])
    .await;
    assert_site_names(&[("y.example", "Y (formerly Twitter)", "Y")]).await;
}

#[test]
fn stored_names_of_these_kinds_are_refused_unless_the_domain_spells_them() {
    let mut wrong = Vec::new();
    for refused in [
        "Search",
        "Main Menu",
        "reCAPTCHA",
        "Hosted By One.com",
        "Contoso Press Logo",
        "Slot Gacor Hari Ini",
        "Betting Sites CA",
        "Maintenance Mode",
        "Roundcube Webmail",
        "WhatsApp",
        "Contoso Facebook page",
        "Test",
    ] {
        if !refuses_company_name("northwind.example", refused) {
            wrong.push(format!("{refused:?} on northwind.example is kept"));
        }
    }
    for (domain, kept) in [
        ("northwind.example", "Northwind Dental -"),
        ("northwind.example", "Northwind Dental Logo"),
        ("northwind.example", "Northwind Dental is under maintenance"),
        ("northwind.example", "Northwind Facebook pagina"),
        ("search.example", "Search"),
        ("recaptcha.example", "reCAPTCHA"),
        ("fabrikambetting.example", "Fabrikam Betting"),
        ("y.example", "Y (formerly Twitter)"),
        ("twitter.example", "Y (formerly Twitter)"),
        ("nwrc.example", "Northwind Resort & Casino"),
        ("ocs.example", "OmegaCorp Solutions"),
        ("los.example", "Log-On Systems"),
        ("fi.example", "Fashion Icon"),
        ("gns.example", "Global Network Solutions"),
        ("csc.example", "Contoso Slot Cars UK"),
        ("jc.example", "Jackpot Candles.com"),
        ("nscra.example", "Slot Car Nationals 2026"),
        ("npc.example", "Northwind Poker & Casino Club"),
        ("fs.example", "Fotogel Studio"),
        ("smp.example", "Hosted by St. Mary Parish"),
    ] {
        if refuses_company_name(domain, kept) {
            wrong.push(format!("{kept:?} on {domain} is refused"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
