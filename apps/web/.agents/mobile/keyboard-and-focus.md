# Keyboard and focus

Read when a touch change opens a field, puts UI over an editor, or has to stay clear of the phone keyboard.

## Raise the keyboard inside the tap

iOS raises the keyboard only for a focus that happens synchronously inside the user's tap.

- **DO** focus inputs on user intent only, never on mount or on a timer.
- **DO** call `triggerFocusNewElement(selector)` from `@core/directive/focusInput` inside the tap that opens a dialog or composer whose field mounts later; it holds the keyboard on a stand-in until the field appears.
- **DO** pass `{ touchOnly: true }` when desktop focus should stay with the opened view.
- **DO** use the shared selectors (`RENAME_FIELD_SELECTOR`, `NEW_TASK_TITLE_SELECTOR`) and mark a new rename dialog's field with `RENAME_FIELD_ATTRIBUTE`.
- **DO** give a create menu item a `raiseKeyboard` callback instead of focusing after the menu closes.
- On touch, Enter in a composer inserts a newline; sending is a button.

```tsx
export const openBulkEditModal = (session: BulkEditSession) => {
  // ✅ inside the tap, before the field exists
  if (session.view === 'rename')
    triggerFocusNewElement(RENAME_FIELD_SELECTOR, { touchOnly: true });
  setModalOpen(true);
  setGlobalSession(session);
};
// ❌ focusing the field in onMount: iOS won't raise the keyboard
```

## UI over an editor

UI drawn over an editor (a toolbar, a pill, a picker) must never take focus, or the keyboard drops and the selection is lost.

- **DO** cancel `pointerdown` and `mousedown` on the overlay's root, or use `usePreserveFocusOnButtonTaps`.
- **DO** mark sibling regions that may be tapped while typing `data-keep-keyboard`.
- **DO** dismiss the keyboard on an outside tap with `useTouchOutsideToDismissKeyboard`.
- **DON'T** remount a focused editor; hide controls with `hidden`, not `opacity-0`, so they can't take taps or focus.

```tsx
const keepEditorFocus = (event: Event) => event.preventDefault();

<div onPointerDown={keepEditorFocus} onMouseDown={keepEditorFocus}>
  {/* toolbar buttons */}
</div>
```

## Swipe to dismiss

- iOS swipe-down dismisses the keyboard (`SwipeDownDismissKeyboard`).
- **DO** mark a composer's own scroll box `data-composer-scroll` so a drag there scrolls the draft first; a `textarea` already counts.

## Keep fields visible

- **DO** read keyboard state in JS with `virtualKeyboardVisible()`.
- **DO** size with `var(--dvh,1dvh)` and `var(--virtual-keyboard-height,0px)`, fallbacks included.
- `MobileDrawer.Content` already reveals a focused field inside `MobileDrawer.ScrollBody`, scrolling only when the keyboard covers it; put a sheet's fields in the scroll body to get this.
- **DO** call `scrollToFocusedInput` (exported by `MobileDrawer`) from the `onFocusIn` of any other scroll container that holds fields.
- A field in pinned chrome is never scrolled into view; pinned chrome already sits above the keyboard.
- **DO** remeasure iOS viewport clearance on fold and rotation.
- **DO** render collapsed inputs at the focused height (`CollapsedInput`), so focusing doesn't shift the layout.

```tsx
// A scroll container that is not a MobileDrawer.ScrollBody
<div class="min-h-0 flex-1 overflow-y-auto" onFocusIn={(event) => scrollToFocusedInput(event)}>
  {fields}
</div>
```
