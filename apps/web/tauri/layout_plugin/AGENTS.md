# iOS layout bridge

Projects the current WKWebView's UIKit traits into root HTML attributes
(`ios/Sources/NativeLayoutObserver.swift`). No app-data or network access, no
commands.

## Gotchas

- `data-native-navigation-edge` is a physical `left`, `right`, or `bottom`
  edge. Position custom navigation inside UIKit's `.bar(onEdge:extent:)`
  region, published as `--native-navigation-*`: the content safe area excludes
  the whole system column, so a dock outside it makes a second column.
- Read the bar extent from `--mobile-chrome-button-size` after each document
  load and reserve only the bar width beyond the existing content inset.
- `data-native-horizontal-size-class` keeps JS and the `mobile:` CSS variant
  aligned with UIKit's compact/regular width, including Duo and Split View.
- Request current values after every document load. Never infer Duo from its
  model name, a screen dimension, `UIScreen.main`, or interface orientation.
- Keyboard frames feed the existing show/hide bridge from the current
  webview's bottom-edge intersection: a floating or off-window keyboard must
  not reserve its full frame height.
- Older binaries omit the attributes and keep the responsive dock
  ([optional plugins](../../.agents/native-releases.md#optional-native-plugins-that-do-not-raise-the-floor)).

## Checks

- Compile with Xcode 27.1
  ([Xcode version](../../.agents/native-releases.md#xcode-version)); guard new
  APIs with availability checks for iOS 15+.
- On the Duo simulator: closed, open, rotated, partially folded, and both
  Split View sides; then a conventional iPhone. Navigation order, unread
  state, More, search focus, keyboard access, and safe areas on all four edges
  survive resizing.
