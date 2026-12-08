# WebKit pitfalls

Read when something works in Chrome and the iOS Simulator but fails in the iOS app: an overlay that blurs the editor, a file picker that returns nothing, or memory that never frees.

Chromium, Node, and the Simulator hide each of these, so unit tests pass; verify on the platform named in each section.

## Editor overlays cancel `pointerdown` and `mousedown`

On a physical iPhone, WKWebView still synthesizes `mousedown`/`mouseup` for a tap whose `pointerdown` was cancelled; Chrome and the Simulator don't.
The synthetic `mousedown` moves focus to the nearest mouse-focusable ancestor (a `<button>` isn't mouse-focusable on iOS, so it lands on a `tabindex` container).
That blurs the `contenteditable`, dismisses the keyboard, and closes focus-keyed popups, while the DOM selection survives.

- **DO** cancel both `pointerdown` and `mousedown` on an overlay that must not steal focus (toolbars, popups, paging chevrons).
- **DO** put the handlers on the overlay's root container, so dividers and gaps between buttons are covered too.
- **DON'T** rely on `pointerdown` alone because it works in Chrome.

```tsx
const keepEditorFocus = (event: Event) => event.preventDefault();

return (
  <div
    class="relative flex touch-pan-y flex-row items-center"
    onPointerDown={keepEditorFocus}
    onMouseDown={keepEditorFocus} // ✅ pointerdown alone loses focus on device
  >
    {/* … */}
  </div>
);
```

To confirm on a device:

1. Treat a deterministic device-only failure as an event-model difference, not tap precision.
2. Add a temporary bubble-phase `window` listener that logs `touchstart`, `touchend`, `pointerdown`, `pointerup`, `mousedown`, `mouseup`, `click`, `focusin`, `focusout`, and `selectionchange` with `target`, `defaultPrevented`, `relatedTarget`, and `document.activeElement`, under a prefix you can filter the console on; log `new Error().stack` in the popup's close setter.
3. Reproduce on the device with Safari Web Inspector (Develop → device → Macro webview); a `mousedown` after a `pointerdown` with `defaultPrevented: true`, then a `focusout` into a container, confirms it.
4. Strip the instrumentation before committing.

## Keep `<input type="file">` attached

WebKit drops a picker's result if it garbage-collects the input that opened it, and nothing keeps a detached `document.createElement('input')` alive while the iOS photo and file pickers stay open.

- **DO** use the `fileSelector` directive (`@core/directive/fileSelector`) instead of building an input.
- **DO** append a hand-built input to the document before `click()`, and remove it on `change` or `cancel`.
- **DO** check that the owning control is still connected before handling `change`: it may have unmounted while the picker was open.
- **DON'T** click a detached input, or remove it in a cleanup that can run while the picker is open.

```ts
const input = document.createElement('input');
input.type = 'file';
input.style.display = 'none';
input.addEventListener('cancel', () => input.remove());
input.addEventListener('change', () => {
  input.remove();
  if (!element.isConnected) return; // the control was removed while the picker was open
  onSelect(Array.from(input.files ?? []));
});
document.body.append(input); // ✅ keeps the input alive until the picker answers
input.click();
```

Verify in the iOS Simulator: trigger `Heap.gc` over Web Inspector while the picker is open, then pick a file.

## Stream callbacks never reach their stream

WebKit never collects a `ReadableStream` or `TransformStream` whose `start`, `pull`, `cancel`, or `flush` callback can reach it, including through a closure scope shared with the enclosing function.
It then leaks everything that scope reaches, such as a whole `Response`.
Chromium and Node collect it, so unit tests miss this.

- **DO** build stream callbacks in a separate helper that receives only the values they need.
- **DON'T** let a callback reach the stream, its `Response`, or a closure holding either.
- **DON'T** let a caller's `AbortSignal` listener close over the `Response` either.
- **DO** keep `patches/@tauri-apps%2Fplugin-http@*.patch` when upgrading `@tauri-apps/plugin-http`: it carries the same fix for the plugin's own response streams.

```ts
// ❌ `pull` shares the function scope that holds `response`
function bodyStream(response: Response) {
  const reader = response.body!.getReader();
  return new ReadableStream<Uint8Array>({
    async pull(controller) { /* … reader … */ },
  });
}

// ✅ the callbacks are built where only the reader is in scope
function readerSource(reader: ReadableStreamDefaultReader<Uint8Array>): UnderlyingDefaultSource<Uint8Array> {
  return {
    async pull(controller) {
      const { done, value } = await reader.read();
      if (done) controller.close();
      else controller.enqueue(value);
    },
    cancel: (reason) => reader.cancel(reason),
  };
}
```

Verify in the iOS Simulator on the **built** bundle, since minifier inlining can merge scopes again:

1. Register a callback-only object (not the stream) with a `FinalizationRegistry`.
2. Drop every reference and trigger `Heap.gc` through Web Inspector.
3. Expect the registry to fire.

Don't watch the stream itself: its wrapper can be collected while a `Response` built from it stays live, so the registry fires too early.
