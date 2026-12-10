//! UIKit sends this warning to the host even when WebContent is unresponsive.
//! The host's only observer of it, so it also has the GraphQL cache let go of
//! the records it keeps decoded.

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
        if let Some(cache) = app.try_state::<graphql_cache_plugin::CacheState>() {
            cache.release_memory(graphql_cache_plugin::MemoryRelease::MemoryWarning);
        }
    });
    // SAFETY: No object filter or operation queue. The callback captures only
    // the Send + Sync AppHandle and uses the diagnostic buffer's and the
    // cache state's mutexes.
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
