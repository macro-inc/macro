//! Windows toasts that open their item when clicked.
//!
//! The notification plugin's toasts carry no launch arguments, so a click
//! reaches nothing. These toasts use protocol activation instead: a click,
//! from the banner or from Action Center after Macro has quit, makes Windows
//! open the toast's `macro://` launch URI through the scheme handler the
//! installer registers (`"Macro.exe" "%1"`). A Macro that is not running starts
//! with the URI and the deep-link plugin keeps it for the frontend; a second
//! Macro hands it to the running one through the single-instance plugin, which
//! brings the window forward. Both reach the frontend as a `navigate`
//! (`notification_activation`).

use serde::{Serialize, Serializer};
use tauri::{AppHandle, Runtime};
use url::Url;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::HSTRING;

use crate::notification_activation::activation_url;

/// The title and body are set as text nodes, which the DOM escapes.
const TOAST_TEMPLATE: &str = r#"<toast activationType="protocol"><visual><binding template="ToastGeneric"><text/><text/></binding></visual></toast>"#;

/// PowerShell's AppUserModelID, which a build run from Cargo's target
/// directory shows its toasts under because no shortcut carries its own, as
/// the notification plugin does.
const DEV_APP_ID: &str =
    r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

#[derive(Debug, thiserror::Error)]
pub enum NotificationError {
    #[error("Windows notification failed: {0}")]
    Toast(#[from] windows::core::Error),
}

impl Serialize for NotificationError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Shows a toast under the app's AppUserModelID, the identifier the installer
/// stamps on the Start menu shortcut. Windows shows nothing for an id no
/// shortcut carries.
///
/// Every argument after `body` is optional so frontends and native builds of
/// different versions keep working together.
#[tauri::command]
#[tracing::instrument(
    name = "notification.desktop_deliver",
    skip_all,
    fields(notification_id),
    err
)]
pub async fn send_windows_notification<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    body: Option<String>,
    notification_id: Option<String>,
    silent: Option<bool>,
) -> Result<(), NotificationError> {
    if let Some(notification_id) = &notification_id {
        tracing::Span::current().record("notification_id", notification_id.as_str());
    }
    let launch = notification_id.as_deref().map(activation_url);
    let toast = toast(
        &title,
        body.as_deref(),
        launch.as_ref(),
        silent.unwrap_or(false),
    )?;
    let app_id = if runs_from_target_dir() {
        DEV_APP_ID
    } else {
        app.config().identifier.as_str()
    };
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)?;
    Ok(())
}

fn runs_from_target_dir() -> bool {
    let Ok(exe) = tauri::utils::platform::current_exe() else {
        return false;
    };
    exe.parent().is_some_and(|dir| {
        dir.ends_with(std::path::Path::new("target").join("debug"))
            || dir.ends_with(std::path::Path::new("target").join("release"))
    })
}

fn toast(
    title: &str,
    body: Option<&str>,
    launch: Option<&Url>,
    silent: bool,
) -> windows::core::Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(TOAST_TEMPLATE))?;

    let texts = xml.GetElementsByTagName(&HSTRING::from("text"))?;
    texts.Item(0)?.SetInnerText(&HSTRING::from(title))?;
    texts
        .Item(1)?
        .SetInnerText(&HSTRING::from(body.unwrap_or_default()))?;

    let root = xml.DocumentElement()?;
    // Without a launch URI a click only dismisses the toast.
    if let Some(launch) = launch {
        root.SetAttribute(&HSTRING::from("launch"), &HSTRING::from(launch.as_str()))?;
    }
    // Silent when the app plays its own notification sound for this alert.
    if silent {
        let audio = xml.CreateElement(&HSTRING::from("audio"))?;
        audio.SetAttribute(&HSTRING::from("silent"), &HSTRING::from("true"))?;
        root.AppendChild(&audio)?;
    }

    ToastNotification::CreateToastNotification(&xml)
}

/// A toast click starts a second Macro that hands its URI to the running one
/// and exits. Windows lets only the process the click started take the
/// foreground, so the running Macro's window would only flash in the taskbar;
/// pass the right on before the hand-over, as Chromium does for its own
/// single-instance hand-off. Harmless when this Macro is the first one.
pub fn allow_activated_instance_to_take_foreground() {
    let link_prefix = format!("{}:", crate::APP_SCHEME);
    let opened_with_link = std::env::args()
        .skip(1)
        .any(|arg| arg.starts_with(&link_prefix));
    if !opened_with_link {
        return;
    }
    // SAFETY: takes no pointers; it only fails when this process may not
    // set the foreground window itself.
    if let Err(error) = unsafe { AllowSetForegroundWindow(ASFW_ANY) } {
        tracing::debug!(%error, "Could not pass on the foreground");
    }
}
