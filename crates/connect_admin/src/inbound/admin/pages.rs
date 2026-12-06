//! The `/admin` pages' HTML: the layout and stylesheet, the sign-in forms,
//! and the dashboard, rendered from data already read.

use std::sync::LazyLock;

use askama::Template;
use chrono::{DateTime, Utc};
use connect_registry::App;
use html_escape::{encode_double_quoted_attribute as attribute, encode_text as text};

use super::Filters;
use crate::domain::{
    dashboard::DashboardData,
    models::{Totals, UserRow},
};

const API_ROW_SUFFIX: &str = ":api";

/// The admin stylesheet, served at `/admin/style.css`.
pub(super) const STYLE: &str = include_str!("../../../templates/style.css");

// The site's escaping filters and renderer: askama finds `filters::text`
// and `filters::attr` through this import.
pub(super) use connect_site::render::{filters, render_template as render};

#[derive(Template)]
#[template(path = "page.html")]
struct Page<'a> {
    title: &'a str,
    body: &'a str,
    version: &'a str,
}

#[derive(Template)]
#[template(path = "login.html")]
struct Login;

#[derive(Template)]
#[template(path = "code.html")]
struct Code<'a> {
    email: &'a str,
    message: &'a str,
}

#[derive(Template)]
#[template(path = "dashboard.html")]
struct Dashboard<'a> {
    email: &'a str,
    totals: &'a Totals,
    app_rows: &'a str,
    customer_rows: &'a str,
    month: &'a str,
    month_rows: &'a str,
    user: &'a str,
    app_options: &'a str,
    status_options: &'a str,
    clear_link: &'a str,
    user_rows: &'a str,
    more_link: &'a str,
}

static STYLE_VERSION: LazyLock<String> = LazyLock::new(|| connect_site::render::version(STYLE));

/// An admin page: `body` in the layout, under `title`.
pub(super) fn page(title: &str, body: &str) -> String {
    render(&Page {
        title,
        body,
        version: &STYLE_VERSION,
    })
}

/// The sign-in form.
pub(super) fn login_page() -> String {
    page("Admin sign in", &render(&Login))
}

/// The code form. `email` is what was typed, not what was accepted.
pub(super) fn code_page(email: &str, message: &str) -> String {
    page("Admin sign in", &render(&Code { email, message }))
}

/// An app's API grant sits on its own connection row, `<id>:api`.
fn registry_app<'a>(apps: &'a [App], id: &str) -> Option<&'a App> {
    let id = id.strip_suffix(API_ROW_SUFFIX).unwrap_or(id);
    apps.iter().find(|app| app.id.as_str() == id)
}

fn app_name(apps: &[App], id: &str) -> String {
    match registry_app(apps, id) {
        Some(app) if id.ends_with(API_ROW_SUFFIX) => format!("{} API", app.name),
        Some(app) => app.name.clone(),
        None => id.to_owned(),
    }
}

/// The catalog's icon, or the name's first letter for an app without one.
fn app_icon(apps: &[App], id: &str) -> String {
    let app = registry_app(apps, id);
    if let Some((app, icon)) = app.and_then(|app| Some((app, app.icon_svg?))) {
        return format!(
            "<img class=\"icon\" src=\"/v1/catalog/{id}/icon.svg?v={version}\" alt=\"\" width=\"20\" height=\"20\">",
            id = attribute(app.id.as_str()),
            version = connect_site::render::icon_version(icon),
        );
    }
    let name = app_name(apps, id);
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    format!(
        "<span class=\"icon\" aria-hidden=\"true\">{}</span>",
        text(&initial)
    )
}

fn status_label(status: &str) -> &str {
    match status {
        "active" => "Active",
        "needs_reauth" => "Needs re-auth",
        "suspended" => "Suspended",
        other => other,
    }
}

fn time(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

fn option(value: &str, label: &str, selected: Option<&str>) -> String {
    format!(
        "<option value=\"{value}\"{selected}>{label}</option>",
        value = attribute(value),
        selected = if selected == Some(value) {
            " selected"
        } else {
            ""
        },
        label = text(label),
    )
}

fn user_row(apps: &[App], user: &UserRow) -> String {
    format!(
        "<tr><td>{customer}</td><td>{user_id}</td>\
         <td><span class=\"app\">{icon}{app}</span></td>\
         <td><span class=\"status{warn}\">{status}</span></td>\
         <td>{connected}</td><td>{expiry}</td></tr>\n",
        customer = text(&user.customer),
        user_id = text(&user.external_user_id),
        icon = app_icon(apps, &user.app_id),
        app = text(&app_name(apps, &user.app_id)),
        warn = if user.status == "active" { "" } else { " warn" },
        status = match &user.reauth_reason {
            Some(reason) =>
                text(&format!("{} ({reason})", status_label(&user.status))).into_owned(),
            None => text(status_label(&user.status)).into_owned(),
        },
        connected = time(user.connected_at),
        expiry = user.token_expires_at.map_or_else(|| "-".to_owned(), time),
    )
}

/// The `/admin` page for `data`, signed in as `email`, with `filters` set.
pub(super) fn render_dashboard(
    data: &DashboardData,
    apps: &[App],
    email: &str,
    filters: &Filters,
) -> String {
    let DashboardData {
        totals,
        app_counts,
        customers,
        month,
        users,
        more,
        as_of,
    } = data;
    let app_rows: String = app_counts
        .iter()
        .map(|app| {
            format!(
                "<tr><td><a class=\"app\" href=\"{url}\">{icon}{name}</a></td><td>{active}</td><td>{needs_reauth}</td></tr>\n",
                url = attribute(&filters.app_url(&app.app_id)),
                icon = app_icon(apps, &app.app_id),
                name = text(&app_name(apps, &app.app_id)),
                active = app.active,
                needs_reauth = app.needs_reauth,
            )
        })
        .collect();
    let customer_rows: String = customers
        .iter()
        .map(|customer| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                text(&customer.name),
                customer.users,
                customer.connections,
            )
        })
        .collect();
    let month_rows: String = month
        .iter()
        .map(|customer| {
            format!(
                "<tr><td>{name}</td><td><span class=\"status{warn}\">{status}</span></td>\
                 <td>{keys}</td><td>{users}</td><td>{requests}</td></tr>\n",
                name = text(&customer.name),
                warn = if customer.status == "active" {
                    ""
                } else {
                    " warn"
                },
                status = text(status_label(&customer.status)),
                keys = customer.active_keys,
                users = customer.active_users,
                requests = customer.requests,
            )
        })
        .collect();
    let mut app_choices: Vec<(String, &str)> = app_counts
        .iter()
        .map(|app| (app_name(apps, &app.app_id), app.app_id.as_str()))
        .collect();
    app_choices.sort_by_key(|(name, _)| name.to_lowercase());
    let app_options: String = app_choices
        .iter()
        .map(|(name, id)| option(id, name, filters.app.as_deref()))
        .collect();
    let status_options: String = ["active", "needs_reauth"]
        .iter()
        .map(|status| option(status, status_label(status), filters.status.as_deref()))
        .collect();
    let user_rows: String = if users.is_empty() {
        "<tr><td colspan=\"6\">No connections match.</td></tr>\n".to_owned()
    } else {
        users.iter().map(|user| user_row(apps, user)).collect()
    };
    let more_link = if *more {
        format!(
            "<p><a href=\"{}\">More</a></p>",
            attribute(&filters.next_page_url())
        )
    } else {
        String::new()
    };
    let clear_link = if filters.is_empty() {
        ""
    } else {
        "<a href=\"/admin#connections\">Clear</a>"
    };
    let month_label = as_of.format("%Y-%m").to_string();
    page(
        "Admin",
        &render(&Dashboard {
            email,
            totals,
            app_rows: &app_rows,
            customer_rows: &customer_rows,
            month: &month_label,
            month_rows: &month_rows,
            user: filters.user.as_deref().unwrap_or_default(),
            app_options: &app_options,
            status_options: &status_options,
            clear_link,
            user_rows: &user_rows,
            more_link: &more_link,
        }),
    )
}

#[cfg(test)]
mod test;
