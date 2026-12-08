# Toasts

Read when showing a notification, an Undo or Open action after an operation, or a setup or recovery prompt.

## When to toast

- **DO** use `toast` from `@core/component/Toast/Toast`; never add a second toast service.
- **DON'T** call `toast.success` when the UI already shows the result.
- **DO** reserve `toast.success` for outcomes the user cannot see (off screen, in another view) or that need Undo or Open; use `toast.alert` or `toast.loading` otherwise.
- **DON'T** toast a copy from a control that stays on screen; only a keyboard shortcut or command-menu copy confirms with a toast.

## API

- Methods: `success`, `failure`, `alert`, `loading`, `promise`, `custom`, `embed`, `dismiss`.
- Options: `subtext` (the description), `titleIcon`, `actions` (`{ label, icon, trailingIcon, variant, onClick, keepFocus }`), `actionLayout`, `dismissStyle`, `showCloseButton`, `persistent`, `replace`, `duration`, `hideOnMobile`.
- `replace` updates one process's toast in place instead of queueing another.
- `toast.custom(config, options)` adds `icon`, `color`, `titleColor`, `content`, `dismissLabel`, and `onUserDismiss`.
- **DO** pair `persistent: true` with `onCleanup(() => toast.dismiss(id))`; a persistent toast stays until dismissed on desktop and until the next notice on mobile.
- **DO** put dismissal side effects in `onUserDismiss`, not in a Hide action.
- **DO** give `toast.custom` text fields as getters (`get title() { return t('…'); }`): its config lives as long as the toast, so labels then follow language changes; `content` is already a render function.

```tsx
toast.success(t('drive.folderCreated'), {
  subtext: folderName,
  titleIcon: FolderIcon,
  actions: [{ label: t('common.open'), icon: ArrowSquareOutIcon, trailingIcon: true, onClick: openFolder }],
  actionLayout: 'inline',
});
```

## Copy

- **DO** keep titles short; put names and recovery steps in `subtext`, with no trailing period.
- **DO** keep descriptions in neutral ink, even on recovery prompts.

## Actions and layout

- With a description or `content`, actions sit below it even with `actionLayout: 'inline'`.
- Without a description, one action sits inline and several stack.
- **DO** use the default dismissal, a secondary Dismiss action, unless the toast is an Undo or navigation toast: those use `dismissStyle: 'icon'`, a desktop close icon.
- **DO** label setup-prompt dismissal `dismissLabel: t('common.notNow')` and recovery or update prompts `t('common.maybeLater')`.
- **DO** keep the close icon on desktop toasts without actions.
- `showCloseButton: false` hides only the control; Escape, swipe, and expiry still dismiss.

## Icons

- **DO** add action icons only where they clarify: `arrow-counter-clockwise` before the label for Undo, retry, reload, and reconnect; `arrow-square-out` for Open and `square-half` for Open split (secondary, before Open), both with `trailingIcon: true`.
- **DON'T** add icons to Dismiss, Not now, Maybe later, or View; `x` appears only on the close icon and Cancel.
- **DO** give setup prompts an accent subject icon (`calendar`, `tray-arrow-down`) and recovery prompts a danger title with `envelope`, `calendar`, or `plug`; draft-save recovery uses `exclamation-mark`.
- **DO** use `Spinner` for loading icons (`decorative` when the text names the operation), and keep a determinate progress bar when progress is known.
- Status icons anchor to the title's first line, and the desktop close icon is a ghost `icon-sm` Button.

## Surfaces and platforms

- **DON'T** add surface colors: toasts own `--color-toast`.
- **DO** keep desktop and mobile sizing independent; mobile notices swipe away and show no close icon.
- **DON'T** change desktop queueing, mobile replacement, the separate persistent regions, or existing suppression.
- **DON'T** render `ToastContent` outside isolated gallery regions.

## Fixed treatments

- Folder create or upload: success check, folder glyph as `titleIcon`, one inline Open.
- Android file preparation: one danger Cancel and no Dismiss.
- Draft-save recovery: the only action is Save as new draft, with a desktop close icon.
- App-update titles stay neutral.
