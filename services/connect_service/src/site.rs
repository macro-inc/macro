//! The public site's one layout, stylesheet, and the pages with no data of
//! their own: the homepage, `/llms.txt`, the policies, and `/connected`.

use std::sync::LazyLock;

use axum::{Router, http::header, response::IntoResponse, routing::get};
use html_escape::{encode_double_quoted_attribute as attribute, encode_text as text};
use sha2::{Digest as _, Sha256};

use crate::AppState;

const CSS: &str = include_str!("../pages/site.css");

/// The fonts Macro's web app ships, Latin subsets of the variable cuts, served
/// from here because the content security policy loads nothing from elsewhere.
/// Each path names its version, since assets are cached for good. Licenses:
/// `pages/fonts/LICENSE.txt`.
const FONTS: [(&str, &[u8]); 2] = [
    (
        "/assets/fonts/inter-5.3.0.woff2",
        include_bytes!("../pages/fonts/inter-5.3.0.woff2"),
    ),
    (
        "/assets/fonts/roboto-mono-5.3.0.woff2",
        include_bytes!("../pages/fonts/roboto-mono-5.3.0.woff2"),
    ),
];

/// Copies the text of the element a `data-copy` button names.
const COPY_JS: &str = include_str!("../pages/copy.js");

/// Loads the site's one script, which copies the text of the element a
/// `data-copy` button names.
static SCRIPT: LazyLock<String> = LazyLock::new(|| {
    format!(
        r#"<script src="/assets/copy.js?v={}"></script>"#,
        version(COPY_JS)
    )
});

/// The stylesheet's link, versioned so it can be cached for good.
static STYLESHEET: LazyLock<String> = LazyLock::new(|| {
    format!(
        r#"<link rel="stylesheet" href="/assets/site.css?v={}">"#,
        version(CSS)
    )
});

const DESCRIPTION: &str = "First-party access to your users' tools: each vendor's own MCP server, over the vendor's own OAuth.";

/// Tells an agent reading a page where its instructions are.
const AGENTS_LINK: &str =
    r#"<link rel="alternate" type="text/plain" href="/llms.txt" title="Instructions for agents">"#;

fn head(title: &str, extra: &str) -> String {
    format!(
        r##"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><meta name="description" content="{description}"><meta name="theme-color" content="#0e0e0e" media="(prefers-color-scheme: dark)"><meta name="theme-color" content="#f5f5f5" media="(prefers-color-scheme: light)">{extra}{stylesheet}</head>
<body>
"##,
        title = text(title),
        description = attribute(DESCRIPTION),
        stylesheet = *STYLESHEET,
    )
}

/// A page of the site: `body` between the navigation and the footer.
/// `signup` says whether this deployment takes signups, which the navigation
/// only offers where it does. It loads and runs nothing.
pub fn page(title: &str, body: &str, signup: bool) -> String {
    chrome(title, body, signup, "", "")
}

/// A page with copy buttons (`data-copy`), which need the site's one script,
/// and the pointer to `/llms.txt` in its head.
pub fn page_with_copy(title: &str, body: &str, signup: bool) -> String {
    chrome(title, body, signup, AGENTS_LINK, &SCRIPT)
}

fn chrome(title: &str, body: &str, signup: bool, head_extra: &str, script: &str) -> String {
    let key = if signup {
        r#"<a class="btn small" href="/signup">Get a key</a>"#
    } else {
        ""
    };
    format!(
        r#"{head}<header class="top"><div class="wrap"><a class="mark" href="/">Macro Connect</a><nav><a href="/catalog">Catalog</a><a href="/#agents">Agents</a><a href="/openapi.json">API</a>{key}</nav></div></header>
<main>
{body}
</main>
<footer class="foot"><div class="wrap"><span>Macro Connect is operated by Coparse, Inc. dba Macro. Questions: support@macro.com</span><nav><a href="/catalog">Catalog</a><a href="/llms.txt">llms.txt</a><a href="/privacy">Privacy</a><a href="/terms">Terms</a></nav></div></footer>
{script}
</body>
</html>
"#,
        head = head(title, head_extra),
    )
}

/// A long-form page: a policy, or the Slack listing page.
pub fn prose(title: &str, body: &str, signup: bool) -> String {
    page(
        title,
        &format!(r#"<div class="wrap page"><div class="prose">{body}</div></div>"#),
        signup,
    )
}

/// The connect flow's footer: Connect's own policies, which cover what a user
/// grants on the way to a vendor.
const FLOW_FOOT: &str = r#"<footer class="foot"><div class="wrap"><span>Macro Connect</span><nav><a href="/privacy">Privacy</a><a href="/terms">Terms</a></nav></div></footer>"#;

/// A page of a connect flow, which a customer's user sees on the way to a
/// vendor: one column and no navigation, because nothing on the site is
/// theirs to browse, only Connect's policies in the footer.
pub fn bare(title: &str, body: &str) -> String {
    format!(
        r#"{head}<header class="top"><div class="wrap"><span class="mark">Macro Connect</span></div></header>
<main><div class="wrap"><div class="card wide">
{body}
</div></div></main>
{FLOW_FOOT}
</body>
</html>
"#,
        head = head(title, ""),
    )
}

/// Where a submitted connect form goes on to the vendor. Browsers hold a form's
/// redirects to the page's `form-action`, and the vendor's host can be one the
/// user just typed, so the form is answered with this page instead of a
/// redirect: it navigates on by itself, and its link does if that's blocked.
pub fn onward(url: &str) -> String {
    let url = attribute(url);
    format!(
        r#"{head}<header class="top"><div class="wrap"><span class="mark">Macro Connect</span></div></header>
<main><div class="wrap"><div class="card wide">
<span class="label dim">Macro Connect</span><h1>On to the sign-in</h1><p><a class="btn" href="{url}">Continue</a></p>
</div></div></main>
{FLOW_FOOT}
</body>
</html>
"#,
        head = head(
            "Continue | Macro Connect",
            &format!(r#"<meta http-equiv="refresh" content="0;url={url}">"#)
        ),
    )
}

/// Keeps the blocks between `<!--open-->` or `<!--closed-->` markers that
/// match `signup`, and drops the others.
fn gated(template: &str, signup: bool) -> String {
    let (keep, drop) = if signup {
        ("open", "closed")
    } else {
        ("closed", "open")
    };
    let (start, end) = (format!("<!--{drop}-->"), format!("<!--/{drop}-->"));
    let mut rest = template;
    let mut out = String::with_capacity(template.len());
    while let Some(at) = rest.find(&start) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        rest = tail
            .find(&end)
            .map_or("", |close| &tail[close + end.len()..]);
    }
    out.push_str(rest);
    out.replace(&format!("<!--{keep}-->"), "")
        .replace(&format!("<!--/{keep}-->"), "")
}

/// The homepage. `base` is this deployment's public URL and `live` the number
/// of apps people can connect on it.
pub fn home(signup: bool, base: &str, live: usize) -> String {
    let body = gated(include_str!("../pages/index.html"), signup)
        .replace("{{BASE}}", &text(base))
        .replace("{{LIVE}}", &live.to_string());
    page_with_copy("Macro Connect", &body, signup)
}

/// `/llms.txt`: what an agent needs to get a key and use it, as plain text.
pub fn llms(signup: bool, base: &str) -> String {
    gated(include_str!("../pages/llms.txt"), signup).replace("{{BASE}}", base)
}

/// Where a connect flow ends when its session named no `redirect_url`.
/// `app` is the app's catalog name, or its id when the catalog doesn't know it.
pub fn connected(status: Option<&str>, app: Option<&str>, reason: Option<&str>) -> String {
    let app = app.map_or_else(|| "the app".to_owned(), |name| text(name).into_owned());
    let body = match status {
        Some("connected") => format!(
            r#"<span class="label">Connected</span><h1>{app} is connected</h1><p>You can close this window and go back to where you came from.</p>"#
        ),
        Some(_) => format!(
            r#"<span class="label bad">Not connected</span><h1>{app} didn't connect</h1><p>Close this window and try again from where you came from.</p><p class="fine">Reason: <code>{}</code></p>"#,
            text(reason.unwrap_or("unknown"))
        ),
        None => r#"<span class="label dim">Macro Connect</span><h1>Nothing to see here</h1><p>This is where a connect link ends. Start one from the product you want to connect.</p>"#.to_owned(),
    };
    bare("Macro Connect", &body)
}

/// The first 12 hex digits of an asset's SHA-256: a URL that changes with it.
pub fn version(asset: &str) -> String {
    Sha256::digest(asset.as_bytes())
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A static asset, cached for a year: its URL carries its version.
fn asset(content_type: &'static str, body: impl IntoResponse + 'static) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        body,
    )
}

/// The site's stylesheet, scripts and fonts. Pages load them from here,
/// because the content security policy runs no inline style or script and
/// loads no font from elsewhere.
pub fn routes() -> Router<AppState> {
    let fonts = FONTS.iter().fold(Router::new(), |router, &(path, bytes)| {
        router.route(path, get(move || async move { asset("font/woff2", bytes) }))
    });
    fonts
        .route(
            "/assets/site.css",
            get(|| async { asset("text/css; charset=utf-8", CSS) }),
        )
        .route(
            "/assets/copy.js",
            get(|| async { asset("text/javascript; charset=utf-8", COPY_JS) }),
        )
}

#[cfg(test)]
mod test;
