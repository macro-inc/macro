//! The connect flow's pages: the setup forms before the vendor's consent,
//! what a refused form says, and the static pages a connect can end on.

use connect_site::{render, render::html_escape};

use crate::domain::oauth::{
    ApiKeyRejection, ApiKeySetup, CustomerAppSetup, RequiredOrgSetup, TenantClientSetup,
    TenantSetup,
};

/// What the user's own app page says when the client entered wasn't one.
pub(super) const CUSTOMER_APP_REJECTED: &str = "That doesn't look like a Client ID and Client Secret. Copy them from the app's Basic Information page.";

/// Shown before the vendor's page, whose own error for this tells the user
/// nothing they can act on.
pub fn org_setup_page(setup: &RequiredOrgSetup) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let settings_url = html_escape(&setup.setup.settings_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The URL to add:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If your admin already did this, continue. Otherwise send them this:</p>
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>Where to do this</a></p>
<p><a class="btn" href="?proceed=1">Continue to {name}</a></p>"#
    );
    render::bare(&title, &body)
}

/// What the API key page says about a refused key, as HTML.
pub(super) fn api_key_rejection_message(setup: &ApiKeySetup, rejection: ApiKeyRejection) -> String {
    let label = html_escape(&setup.label);
    match rejection {
        ApiKeyRejection::Refused => {
            format!("{label} wasn't accepted. Check it and paste it again.")
        }
        ApiKeyRejection::Unchecked => {
            "Couldn't check the key with the vendor. Try again.".to_owned()
        }
        ApiKeyRejection::Invalid => match &setup.prefix {
            Some(prefix) => format!(
                "That isn't a {label}. It starts with <code>{}</code>.",
                html_escape(prefix)
            ),
            None => format!("That isn't a {label}."),
        },
    }
}

/// Where a connect that failed before the vendor's page ends, when the
/// customer can't be told.
pub fn connect_failed_page() -> String {
    render::bare(
        "Couldn't connect",
        include_str!("pages/failed.html").trim_end(),
    )
}

/// The page for a connect link whose session expired or was used.
pub fn expired_connect_page_html() -> String {
    render::bare(
        "This link expired",
        include_str!("pages/expired.html").trim_end(),
    )
}

/// The page for an install started from the vendor's side, which has no
/// customer to return to.
pub fn installed_page_html() -> String {
    render::bare("Installed", include_str!("pages/installed.html").trim_end())
}

/// Asks for the user's own key, for an app whose API takes only keys. `error`
/// is HTML, already escaped. The key is never sent back.
pub fn api_key_page(setup: &ApiKeySetup, error: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let settings_url = html_escape(&setup.settings_url);
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{name}'s API takes a key you create, not a sign-in. {help}</p>
<p><a href="{settings_url}" target=_blank rel=noopener>How to create one</a></p>
{error}
<form method=post>
<label>{label}<input name=api_key type=password autocomplete=off autocapitalize=off spellcheck=false required autofocus></label>
<button>Continue to {name}</button>
</form>"#
    );
    render::bare(&title, &body)
}

/// Takes an account's own OAuth client and MCP connection from its admin.
/// `rejected` is the connection URL entered when what came with it wasn't
/// usable. The secret is never sent back.
pub fn tenant_client_page(setup: &TenantClientSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let mcp_url = html_escape(&setup.mcp_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The redirect URL to give {name}:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let stored = setup
        .stored_client_id
        .as_deref()
        .map_or(String::new(), |id| {
            format!(
                "<p>This account connects through the client <code>{}</code> today. What you enter here replaces it once you finish signing in.</p>",
                html_escape(id)
            )
        });
    let error = rejected.map_or(String::new(), |_| {
        format!(
            "<p class=error>That didn't look right. The connection URL starts with <code>{mcp_url}/</code> and ends in the connection's id, and the identifier and secret have no spaces.</p>"
        )
    });
    let value = html_escape(rejected.unwrap_or_default());
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If you aren't an admin, send your admin these steps and connect again once they're done. This page works for 10 minutes.</p>
{stored}
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>{name}'s instructions</a></p>
{error}
<form method=post>
<label>Connection URL<input name=connection_url value="{value}" placeholder="{mcp_url}/..." autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client identifier<input name=client_id autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client secret<input name=client_secret type=password autocomplete=off required></label>
<button>Continue to {name}</button>
</form>"#,
        settings_url = html_escape(&setup.setup.settings_url),
    );
    render::bare(&title, &body)
}

/// Asks which vendor account to connect, for an app whose address differs per
/// account. `rejected` is what the user entered when it wasn't one.
pub fn tenant_page(setup: &TenantSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let error = rejected.map_or(String::new(), |_| {
        format!("<p class=error>That isn't a {label}. {help}</p>")
    });
    let value = rejected.or(setup.stored.as_deref()).unwrap_or_default();
    let field = if setup.choices.is_empty() {
        let value = html_escape(value);
        format!(
            r#"<input name=tenant value="{value}" autocomplete=off autocapitalize=off spellcheck=false required autofocus>"#
        )
    } else {
        let options: String = setup
            .choices
            .iter()
            .map(|(choice, choice_label)| {
                let selected = if choice == value { " selected" } else { "" };
                format!(
                    r#"<option value="{}"{selected}>{}</option>"#,
                    html_escape(choice),
                    html_escape(choice_label)
                )
            })
            .collect();
        format!(
            r#"<select name=tenant required autofocus><option value="">Choose one</option>{options}</select>"#
        )
    };
    let byo = if setup.byo {
        format!(
            "<p>Admins: <button name=setup value=1>Set up or replace this account's {name} connection</button></p>"
        )
    } else {
        String::new()
    };
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{help}</p>
{error}
<form method=post>
<label>{label}{field}</label>
<button>Continue to {name}</button>
{byo}
</form>"#
    );
    render::bare(&title, &body)
}

/// The setup page. Everything interpolated is ours or validated: the manifest
/// URL is percent-encoded and a stored client ID is digits and a dot.
pub fn customer_app_page(setup: &CustomerAppSetup, error: Option<&str>) -> String {
    let manifest_url = setup.manifest_url.replace('&', "&amp;");
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let (stored, secret_required) = match &setup.stored_client_id {
        Some(id) => (
            format!(
                "<p>Using your app <code>{id}</code>. <button name=use_stored>Continue with it</button></p><p>Or replace it:</p>"
            ),
            "",
        ),
        None => (String::new(), "required"),
    };
    let title = "Connect Slack";
    let body = format!(
        r#"<h1>Connect Slack</h1>
<p>Slack only opens its AI tools to apps that belong to your workspace, so your workspace needs its own small app. It takes a few minutes, and you only do it once. It stays yours: you can delete it in Slack at any time.</p>
<p>Keep this window open. It works for 10 minutes. If Slack says you can't create apps, a workspace admin has to allow it first.</p>
{error}
<form method=post>
{stored}
<ol>
<li><a href="{manifest_url}" target=_blank rel=noopener>Open Slack's new app page</a> and sign in if it asks. Slack warns that the manifest was created by a 3rd party: that's us, and it's expected. Pick your workspace, click Next, then Create and Install.</li>
<li>A new tab asks you to allow the app. Click Allow. That tab closes itself.</li>
<li>Back on Your Apps, reload the page and open the new Macro Connect app. Under App Credentials, copy the Client ID, click Show next to Client Secret and copy that too. Paste both below.</li>
<li>Click Continue to Slack, then Allow once more. This second one connects your account.</li>
</ol>
<label>Client ID<input name=client_id autocomplete=off {secret_required}></label>
<label>Client Secret<input name=client_secret type=password autocomplete=off {secret_required}></label>
<button>Continue to Slack</button>
</form>"#
    );
    render::bare(title, &body)
}
