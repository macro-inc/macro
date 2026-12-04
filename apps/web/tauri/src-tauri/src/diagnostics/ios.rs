//! UIKit sends this warning to the host even when WebContent is unresponsive.

use std::{cell::RefCell, ptr::NonNull};

use block2::RcBlock;
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol};
use objc2_ui_kit::UIApplicationDidReceiveMemoryWarningNotification;
use tauri::Manager;

use super::{Diagnostics, events::NativeEvent};

thread_local! {
    // Registration is installed once on the UI thread and retained for the host lifetime.
    static OBSERVER: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = const { RefCell::new(None) };
}

pub fn observe_memory_warnings<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    let callback = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Some(state) = app.try_state::<Diagnostics>() {
            state.record_native_event(NativeEvent::MemoryWarning);
        }
        // Release re-materializable native GraphQL cache memory completely off
        // the UI thread (including reading CacheState's mutex, which may be held
        // during initial cache open/schema adoption) before iOS Jetsam terminates
        // the host process.
        let app_for_cache = app.clone();
        tauri::async_runtime::spawn(async move {
            let shrink = app_for_cache
                .try_state::<graphql_cache_plugin::CacheState>()
                .map(|cache| cache.shrink_memory());
            if let Some(shrink) = shrink {
                shrink.await;
            }
        });
    });
    // SAFETY: No object filter or operation queue. The callback captures only
    // the Send + Sync AppHandle and uses the diagnostic buffer's mutex.
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(UIApplicationDidReceiveMemoryWarningNotification),
            None,
            None,
            &callback,
        )
    };
    OBSERVER.with(|slot| *slot.borrow_mut() = Some(observer));
}
