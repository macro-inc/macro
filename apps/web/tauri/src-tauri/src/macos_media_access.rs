//! Camera and microphone authorization for the macOS app.
//!
//! Chrome asks macOS for capture access from its browser process before it
//! opens a device, and turns a refusal into `NotAllowedError`. That code lives
//! in Chrome's own layer, which CEF's Alloy style does not run: Chromium opens
//! the device from a sandboxed helper whatever macOS has decided, so a refusal
//! surfaces as a device error, not a permission one, with no way back from
//! inside the app. The frontend asks here first.

use block2::RcBlock;
use objc2::runtime::{AnyClass, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSBundle, NSString};
use serde::{Deserialize, Serialize, Serializer};
use tokio::sync::mpsc;

#[cfg(test)]
mod test;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static NSString;
    static AVMediaTypeAudio: &'static NSString;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaDevice {
    Camera,
    Microphone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaAccess {
    Granted,
    /// The user refused; only System Settings can allow it again.
    Denied,
    /// A device management profile or parental controls forbid it.
    Restricted,
    /// macOS can't be asked (an unbundled dev build) or answered with a
    /// status this build doesn't know. Capture proceeds as it did before.
    Unknown,
}

#[derive(Debug, thiserror::Error)]
pub enum MediaAccessError {
    #[error("macOS media access callback was dropped")]
    CallbackDropped,
}

impl Serialize for MediaAccessError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// `AVAuthorizationStatus`, an `NSInteger`.
const NOT_DETERMINED: isize = 0;
const RESTRICTED: isize = 1;
const DENIED: isize = 2;
const AUTHORIZED: isize = 3;

/// What an authorization status means for capture, or `None` while the user
/// hasn't been asked yet.
fn access_from_status(status: isize) -> Option<MediaAccess> {
    match status {
        NOT_DETERMINED => None,
        AUTHORIZED => Some(MediaAccess::Granted),
        DENIED => Some(MediaAccess::Denied),
        RESTRICTED => Some(MediaAccess::Restricted),
        _ => Some(MediaAccess::Unknown),
    }
}

fn media_type(device: MediaDevice) -> &'static NSString {
    // SAFETY: AVFoundation's media type constants are immutable NSStrings
    // that live for the whole process.
    unsafe {
        match device {
            MediaDevice::Camera => AVMediaTypeVideo,
            MediaDevice::Microphone => AVMediaTypeAudio,
        }
    }
}

fn usage_description_key(device: MediaDevice) -> &'static str {
    match device {
        MediaDevice::Camera => "NSCameraUsageDescription",
        MediaDevice::Microphone => "NSMicrophoneUsageDescription",
    }
}

/// macOS terminates a process that asks for capture access without declaring
/// why, which is every unbundled dev or test executable.
fn declares_usage(device: MediaDevice) -> bool {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str(usage_description_key(device)))
        .is_some()
}

fn capture_device_class() -> &'static AnyClass {
    class!(AVCaptureDevice)
}

fn authorization_status(device: MediaDevice) -> isize {
    // SAFETY: `authorizationStatusForMediaType:` takes an AVMediaType and
    // returns an AVAuthorizationStatus (NSInteger); it is safe on any thread.
    unsafe {
        msg_send![
            capture_device_class(),
            authorizationStatusForMediaType: media_type(device)
        ]
    }
}

/// Whether the app may capture from `device`, asking the user first (once,
/// ever) when macOS hasn't asked yet. The answer comes after the user
/// responds to the system prompt.
#[tauri::command]
pub async fn request_macos_media_access(
    device: MediaDevice,
) -> Result<MediaAccess, MediaAccessError> {
    if !declares_usage(device) {
        return Ok(MediaAccess::Unknown);
    }
    if let Some(access) = access_from_status(authorization_status(device)) {
        return Ok(access);
    }
    let (sender, mut receiver) = mpsc::channel(1);
    {
        let callback = RcBlock::new(move |granted: Bool| {
            let access = if granted.as_bool() {
                MediaAccess::Granted
            } else {
                MediaAccess::Denied
            };
            // The frontend may have closed while the prompt was open.
            let _ = sender.try_send(access);
        });
        // SAFETY: `requestAccessForMediaType:completionHandler:` copies the
        // block before returning and calls it once, on an arbitrary queue.
        let () = unsafe {
            msg_send![
                capture_device_class(),
                requestAccessForMediaType: media_type(device),
                completionHandler: &*callback
            ]
        };
    }
    receiver
        .recv()
        .await
        .ok_or(MediaAccessError::CallbackDropped)
}
