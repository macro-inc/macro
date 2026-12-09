//! Native iOS bridge to the App Store rating prompt.
#![deny(missing_docs)]

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_app_review);

/// Registers the iOS App Store review request bridge.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("app-review");
    #[cfg(target_os = "ios")]
    let builder = builder.setup(|_app, api| {
        api.register_ios_plugin(init_plugin_app_review)?;
        Ok(())
    });
    builder.build()
}
