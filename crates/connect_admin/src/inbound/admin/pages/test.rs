use chrono::TimeZone as _;

use super::*;
use crate::{
    domain::models::{AppCounts, CustomerCounts, CustomerMonth, Totals},
    inbound::admin::{FAILED_MESSAGE, SENT_MESSAGE, test::assert_page},
};

#[test]
fn sign_in_pages_are_pinned() {
    assert_page("admin_login", &login_page());
    assert_page(
        "admin_code",
        &code_page("\"><script>x</script>@a.example & b", SENT_MESSAGE),
    );
    assert_page(
        "admin_code_failed",
        &code_page("connect@macro.com", FAILED_MESSAGE),
    );
    assert_page(
        "admin_page",
        &page(
            "Too many attempts",
            "<p>Too many attempts. Try again later.</p>",
        ),
    );
}

/// The catalog's Notion, with an icon that doesn't change when the catalog's
/// does, and an app without an icon.
fn apps() -> &'static [App] {
    let all = connect_registry::all_apps().unwrap();
    let mut notion = all
        .iter()
        .find(|app| app.id.as_str() == "notion")
        .unwrap()
        .clone();
    notion.name = "Notion".to_owned();
    notion.icon_svg = Some("<svg></svg>");
    let mut plain = notion.clone();
    plain.id = connect_registry::AppId::parse("plain").unwrap();
    plain.name = "Plain & <Co>".to_owned();
    plain.icon_svg = None;
    Box::leak(vec![notion, plain].into_boxed_slice())
}

fn user(customer: &str, user: &str, app: &str, status: &str, reason: Option<&str>) -> UserRow {
    UserRow {
        customer: customer.to_owned(),
        external_user_id: user.to_owned(),
        app_id: app.to_owned(),
        status: status.to_owned(),
        reauth_reason: reason.map(str::to_owned),
        connected_at: Utc.with_ymd_and_hms(2026, 11, 1, 9, 30, 0).unwrap(),
        token_expires_at: (status == "active")
            .then(|| Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()),
    }
}

#[test]
fn dashboard_is_pinned() {
    let apps = apps();
    let plain = "plain".to_owned();
    let data = DashboardData {
        totals: Totals {
            customers: 2,
            users: 3,
            connections: 4,
            needs_reauth: 1,
        },
        app_counts: vec![
            AppCounts {
                app_id: "notion".to_owned(),
                active: 2,
                needs_reauth: 0,
            },
            AppCounts {
                app_id: "notion:api".to_owned(),
                active: 0,
                needs_reauth: 1,
            },
            AppCounts {
                app_id: plain.clone(),
                active: 1,
                needs_reauth: 0,
            },
            AppCounts {
                app_id: "<i>gone</i>".to_owned(),
                active: 1,
                needs_reauth: 0,
            },
        ],
        customers: vec![
            CustomerCounts {
                name: "Acme <b> & Co".to_owned(),
                users: 2,
                connections: 3,
            },
            CustomerCounts {
                name: "Quiet".to_owned(),
                users: 1,
                connections: 1,
            },
        ],
        month: vec![
            CustomerMonth {
                name: "Acme <b> & Co".to_owned(),
                status: "suspended".to_owned(),
                active_keys: 1,
                active_users: 2,
                requests: 42,
            },
            CustomerMonth {
                name: "Quiet".to_owned(),
                status: "active".to_owned(),
                active_keys: 0,
                active_users: 0,
                requests: 0,
            },
        ],
        users: vec![
            user("Acme <b> & Co", "a&b \"x\"", "notion", "active", None),
            user(
                "Acme <b> & Co",
                "two",
                "notion:api",
                "needs_reauth",
                Some("invalid_grant"),
            ),
            user("Quiet", "three", &plain, "active", None),
            user("Quiet", "four", "<i>gone</i>", "suspended", None),
        ],
        more: true,
        as_of: Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap(),
    };
    let filters = Filters::parse(Some("app=notion&status=active&user=a%26b&page=2"));
    assert_page(
        "admin_dashboard",
        &render_dashboard(&data, apps, "connect@macro.com", &filters),
    );
    let empty = DashboardData {
        users: Vec::new(),
        more: false,
        ..data
    };
    assert_page(
        "admin_dashboard_empty",
        &render_dashboard(&empty, apps, "connect@macro.com", &Filters::default()),
    );
}
