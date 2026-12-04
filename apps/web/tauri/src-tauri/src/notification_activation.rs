//! The deep link a desktop notification opens when it is clicked. macOS keeps
//! it as the notification's identifier; Windows puts it on the toast as its
//! protocol launch URI. Either way it reaches the frontend through the deep-link
//! bridge as a `navigate` to `/notification`, which opens the notification's
//! item, whether the click started Macro or found it running.

use url::Url;

const NOTIFICATION_PATH: &str = "/notification";
const NOTIFICATION_ID_PARAM: &str = "notificationId";

/// `macro:///notification?notificationId=<id>&deliveryId=<uuid>`. The delivery
/// id makes each delivery distinct, so a repeated notification never replaces
/// one already shown.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn activation_url(notification_id: &str) -> Url {
    let mut url = Url::parse(&format!("{}://{NOTIFICATION_PATH}", crate::APP_SCHEME))
        .expect("static notification URL");
    url.query_pairs_mut()
        .append_pair(NOTIFICATION_ID_PARAM, notification_id)
        .append_pair("deliveryId", &uuid::Uuid::new_v4().to_string());
    url
}

/// The notification a deep link opens, if it is a notification's link.
pub(crate) fn notification_id(url: &Url) -> Option<String> {
    if url.path() != NOTIFICATION_PATH {
        return None;
    }
    url.query_pairs()
        .find(|(key, value)| key == NOTIFICATION_ID_PARAM && !value.is_empty())
        .map(|(_, value)| value.into_owned())
}

#[cfg(test)]
mod test;
