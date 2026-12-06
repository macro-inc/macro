//! `--live`'s direct vendor API reads: the table, and the URL each read goes
//! to.

use serde_json::Value;
use url::Url;

/// One small, read-only request made directly to the vendor's API with the
/// exported token: an API connector's OAuth token, or the user's own key for
/// an app whose API takes only that (`[api_key]`, Granola).
pub(crate) struct ApiRead {
    pub(crate) app: &'static str,
    pub(crate) url: ApiUrl,
    /// Headers the vendor's API requires on every request.
    pub(crate) headers: &'static [(&'static str, &'static str)],
    pub(crate) slack_ok: bool,
    /// The exported token is the user's own key (`[api_key]`), given at
    /// connect time, not an OAuth grant: a connection made without one is
    /// MCP-only, and never had an API leg to fail.
    pub(crate) user_key: bool,
}

/// Where an API read goes.
pub(crate) enum ApiUrl {
    Fixed(&'static str),
    /// HighLevel lists nothing without an account id, which its token
    /// carries: [`highlevel_read_url`].
    HighLevelToken,
}

pub(crate) const API_READS: &[ApiRead] = &[
    ApiRead {
        app: "google_drive",
        url: ApiUrl::Fixed("https://www.googleapis.com/drive/v3/files?pageSize=1&fields=files(id)"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_meet",
        url: ApiUrl::Fixed("https://meet.googleapis.com/v2/conferenceRecords?pageSize=1"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_forms",
        url: ApiUrl::Fixed(
            "https://www.googleapis.com/drive/v3/files?pageSize=1&fields=files(id)&q=mimeType%3D%27application%2Fvnd.google-apps.form%27",
        ),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_tasks",
        url: ApiUrl::Fixed("https://tasks.googleapis.com/tasks/v1/users/@me/lists?maxResults=1"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "youtube",
        url: ApiUrl::Fixed("https://www.googleapis.com/youtube/v3/channels?part=id&mine=true"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "slack",
        url: ApiUrl::Fixed("https://slack.com/api/conversations.list?limit=1"),
        headers: &[],
        slack_ok: true,
        user_key: false,
    },
    ApiRead {
        app: "granola",
        url: ApiUrl::Fixed("https://public-api.granola.ai/v1/notes?page_size=1"),
        headers: &[],
        slack_ok: false,
        user_key: true,
    },
    ApiRead {
        app: "highlevel",
        url: ApiUrl::HighLevelToken,
        headers: &[("Version", "2021-07-28")],
        slack_ok: false,
        user_key: false,
    },
];

/// The URL `entry` reads with `token`. Errors never carry the token.
pub(crate) fn api_read_url(entry: &ApiRead, token: &str) -> Result<Url, String> {
    match entry.url {
        ApiUrl::Fixed(url) => Url::parse(url).map_err(|_| "api read: invalid URL".to_owned()),
        ApiUrl::HighLevelToken => highlevel_read_url(token),
    }
}

/// HighLevel's read for `token`, from its JWT payload, unverified (HighLevel
/// checks the signature): a Company token (an agency user's consent) lists
/// the sub-accounts Connect's app is installed on, a Location token (a
/// sub-account user's) reads its own sub-account.
pub(crate) fn highlevel_read_url(token: &str) -> Result<Url, String> {
    const UNREADABLE: &str = "api read: HighLevel's token is not a JWT naming its account";
    let segments: Vec<&str> = token.split('.').collect();
    let [_, payload, _] = segments.as_slice() else {
        return Err(UNREADABLE.to_owned());
    };
    let payload: Value = base64url_decode(payload)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| UNREADABLE.to_owned())?;
    // Ids go into the path and query, so only id characters pass.
    fn id(value: &Value) -> Option<&str> {
        value.as_str().filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
    }
    let mut url = Url::parse("https://services.leadconnectorhq.com").expect("a valid URL");
    match (payload["authClass"].as_str(), id(&payload["authClassId"])) {
        (Some("Location"), Some(location)) => url.set_path(&format!("/locations/{location}")),
        (Some("Company"), Some(company)) => {
            let app = id(&payload["oauthMeta"]["client"]).ok_or_else(|| UNREADABLE.to_owned())?;
            url.set_path("/oauth/installedLocations");
            url.query_pairs_mut()
                .append_pair("companyId", company)
                .append_pair("appId", app)
                .append_pair("isInstalled", "true");
        }
        _ => return Err(UNREADABLE.to_owned()),
    }
    Ok(url)
}

/// Unpadded or padded base64url (RFC 4648 section 5); `None` on any other
/// character.
fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut decoded = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(decoded)
}
