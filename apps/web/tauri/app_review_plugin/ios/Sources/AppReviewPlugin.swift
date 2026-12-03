import StoreKit
import Tauri
import UIKit

/// Asks StoreKit to show the App Store rating prompt. Apple decides whether it
/// appears (at most three times a year per app) and never reports whether it
/// did or what was rated, so the result only says whether the request was made.
final class AppReviewPlugin: Plugin {
    @objc public func requestReview(_ invoke: Invoke) {
        Task { @MainActor in
            // The prompt attaches to a scene; a backgrounded app has no
            // foreground-active one, and then nothing is requested.
            let scene = UIApplication.shared.connectedScenes
                .compactMap { $0 as? UIWindowScene }
                .first { $0.activationState == .foregroundActive }
            guard let scene else {
                invoke.resolve(["requested": false])
                return
            }

            if #available(iOS 16.0, *) {
                AppStore.requestReview(in: scene)
            } else {
                SKStoreReviewController.requestReview(in: scene)
            }
            invoke.resolve(["requested": true])
        }
    }
}

@_cdecl("init_plugin_app_review")
func initPlugin() -> Plugin {
    AppReviewPlugin()
}
