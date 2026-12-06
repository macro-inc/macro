//! The signup page, and the page that shows a new account its key.

use connect_client::wire::SignedUp;
use html_escape::{encode_double_quoted_attribute as attribute, encode_text as text};

use connect_site::render;

/// What a person is told for an error code. Codes are for programs.
fn message(code: &str) -> &'static str {
    match code {
        "invalid_billing_email" => "That doesn't look like an email address.",
        "signup_limit" => "Too many signups right now. Give it a while and try again.",
        _ => "Something went wrong on our side. Try again.",
    }
}

/// The signup form: one field. `error` is an API error code, and `email` what
/// the person typed, so a refused form comes back filled in.
pub fn form(error: Option<&str>, email: &str, base: &str) -> String {
    let error = error.map_or_else(String::new, |code| {
        format!(r#"<p role="alert">{}</p>"#, message(code))
    });
    let body = format!(
        r#"<div class="wrap"><div class="card">
<span class="label">Sign up</span>
<h1>Get a key</h1>
<p>An email address, and you have an account and an API key. Follow the link we email you, and the key reaches your users' tools.</p>
{error}<form method="post" action="/signup">
<label>Email<input name="email" type="email" value="{email}" placeholder="you@example.com" autocomplete="email" autocapitalize="off" spellcheck="false" required autofocus></label>
<div class="hp" aria-hidden="true"><label>Website<input name="website" tabindex="-1" autocomplete="off"></label></div>
<button type="submit">Create account</button>
</form>
<p class="fine">By signing up you agree to the <a href="/terms">Terms</a> and <a href="/privacy">Privacy Policy</a>. Account notices go to this address.</p>
<div class="or"><span class="label dim">Or from a terminal</span></div>
<div class="term"><header><span class="label dim">Same thing, one call</span><button class="ghost small" type="button" data-copy="call">Copy</button></header>
<pre><span class="p">$ </span><span id="call">curl -d email=you@example.com \
    {base}/v1/signup</span></pre></div>
<p class="fine gap">Agents: the rest is at <a href="/llms.txt">/llms.txt</a>.</p>
</div></div>"#,
        email = attribute(email),
        base = text(base),
    );
    render::page_with_copy("Get a key | Macro Connect", &body, true)
}

/// Shown once, right after signup: the key, and what to do with it.
pub fn created(signed: &SignedUp, base: &str) -> String {
    let body = format!(
        r#"<div class="wrap"><div class="card wide">
<span class="label">Account created</span>
<h1>Here's your key</h1>
<p>Copy it now. This is the only time it's shown: Connect keeps a hash of it, not the key.</p>
<div class="key"><code id="key">{secret}</code><button type="button" data-copy="key">Copy</button></div>
<p class="fine">Account <code>{id}</code> for {name}.</p>
<div class="or"><span class="label dim">First: confirm your email</span></div>
<p>We mailed a link to <strong>{email}</strong>. It works once, for 24 hours. Until you follow it, the key manages the account but connect sessions and the MCP gateway answer 403 <code>email_unverified</code>. No mail? <code>POST {base}/v1/account/email/verification</code> with the key sends another.</p>
<div class="or"><span class="label dim">Next: connect a user</span></div>
<div class="term"><header><span class="label dim">Ask for a connect link</span><button class="ghost small" type="button" data-copy="next">Copy</button></header>
<pre id="next">export KEY={secret}
curl {base}/v1/connect-sessions \
  -H "Authorization: Bearer $KEY" \
  --json '{{"external_user_id":"u1","app_id":"todoist"}}'</pre></div>
<p class="gap-l">Open the <code>connect_url</code> it returns and approve on the vendor's screen. Then point an MCP client at <code>{base}/v1/users/u1/mcp/todoist</code> with the same key.</p>
<p>Pick any app from the <a href="/catalog">catalog</a>. Some, Notion and GitHub among them, need your own OAuth client first; <a href="/llms.txt">/llms.txt</a> has that and the rest of the API in one page.</p>
</div></div>"#,
        secret = text(&signed.secret),
        id = text(&signed.account.id),
        name = text(&signed.account.name),
        email = text(signed.account.billing_email.as_deref().unwrap_or_default()),
        base = text(base),
    );
    render::page_with_copy("Your key | Macro Connect", &body, true)
}
