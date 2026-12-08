# Dialogs

Read when adding a dialog, a confirmation, or a dialog opened from a menu, command, or keyboard shortcut.

## Build on Dialog

`Dialog` (`@ui`) is responsive: a centered dialog on desktop and a drawer on phones, with shared focus, labels, and dismissal.

- **DO** name it with `Dialog.Title` (and `Dialog.Description` when there is body copy), or `aria-label` when there is no title.
- **DO** put fixed form actions in exactly one `Dialog.Footer` inside the dialog; on phones it moves outside the drawer's scroll body by itself.
- **DO** give a submit button `form={formId}` when its form is in the body.
- **DO** let a `Panel` inside own desktop sizing and scrolling, with `Panel.Body scroll={!isMobile()}` so the phone drawer scrolls instead.
- **DON'T** make actions sticky inside the scrolling body, or force phones fullscreen.
- **DON'T** build a custom dialog frame from `bg-dialog` or `bg-surface` with its own radius and shadow: `Dialog` owns `elevated-surface`, and a custom dialog root uses that class (FE-67).
- **DON'T** target shared dialog descendants with feature selectors; `ConfirmDialog` takes `bodyClass` and `footerClass` for slot spacing.

```tsx
<Dialog open={open()} onOpenChange={setOpen} position="center" class={isMobile() ? undefined : 'w-118'}>
  <Panel depth={2} class={isMobile() ? undefined : 'max-h-[85dvh] rounded-xl'}>
    <Panel.Header class="px-5">
      <Dialog.Title>{t('settings.editProfile')}</Dialog.Title>
    </Panel.Header>
    <Panel.Body scroll={!isMobile()} class="p-5">
      <form id={formId} class="grid gap-4" onSubmit={save}>{/* fields */}</form>
    </Panel.Body>
    <Dialog.Footer class="justify-end px-5 py-3">
      <Button type="button" variant="ghost" onClick={() => setOpen(false)}>{t('common.cancel')}</Button>
      <Button type="submit" form={formId} loading={saving()}>{t('common.save')}</Button>
    </Dialog.Footer>
  </Panel>
</Dialog>
```

## Actions

- **DO** make Cancel `variant="ghost"` and the main confirm, save, or create action `primary` (the default), which is solid neutral; use `accent` only when the design asks for it.
- **DO** show a pending action with Button's `loading`, not a separate spinner.
- **DO** use the same action order in mobile confirmation drawers.

## Initial focus

Kobalte focuses the first tabbable element when a dialog opens (FE-28).

- **DO** make the autofocus target the first tabbable element: a name dialog's `Input` comes before its buttons.
- **DON'T** override `onOpenAutoFocus` without a proven need, and state the need in a comment.
- **DO** check `document.activeElement` on open and on reopen in the live app after any override.

```tsx
onOpenAutoFocus={(event) => {
  // Space held for push-to-talk must never answer the notice.
  event.preventDefault();
  if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
}}
```

## Confirmations

- **DO** ask a yes/no question with `await confirmDialog({ title, body, confirmLabel, cancelLabel, tone })`; it resolves to `true` only when the user confirms.
- **DO** use `tone: 'danger'` for destructive confirmations and `tone: 'success'` only for positive outcomes.
- **DO** render `ConfirmDialog` yourself when the confirm runs a mutation and must show `pending`.
- **DO** set `dismissible: false` only for a choice the user must make; Escape, the backdrop, and dragging then leave it open.

```tsx
const confirmed = await confirmDialog({
  title: t('promptBlock.confirmTitle'),
  body: <RunPromptWarning prompt={prompt} />,
  confirmLabel: t('promptBlock.proceed'),
  cancelLabel: t('promptBlock.cancel'),
});
if (!confirmed) return;
```

## Dialogs opened from menus and commands

A menu item or command closes its menu before the dialog shows, so the dialog cannot live inside the menu's JSX.

- **DO** open it with `openDialog(Component, props, { key, owner })` or a `useImperativeDialog(Component)` controller, both from `@ui`.
- **DO** write the component to take `ManagedDialogProps` (`open`, `onOpenChange`) and own its `<Dialog>`.
- **DO** pass a `key` to reuse an already open dialog instead of opening a second copy.
- **DO** capture `owner` with `getOwner()` while the calling component is created when the dialog must close with it; event handlers run without an owner.
- **DON'T** pass the owner of a menu that closes when the dialog opens: the dialog would close with the menu.
- **DO** wrap a lazily loaded dialog in its own `ErrorBoundary` and `<Suspense fallback={null}>`: the dialog host's per-entry boundary renders nothing while the chunk loads and catches no errors, so a failed chunk reaches the opener's owner.

```tsx
const ProjectActionDialog = lazyNamed(() => import('./views/project-action'), 'ProjectActionDialog');

function LoadedProjectActionDialog(props: ManagedDialogProps & { action: ProjectAction }) {
  return (
    <ErrorBoundary
      fallback={() => {
        toast.failure(t('entityActions.toastProjectActionLoadFailed'), { subtext: t('common.pleaseTryAgain') });
        queueMicrotask(() => props.onOpenChange(false));
        return null;
      }}
    >
      <Suspense fallback={null}>
        <ProjectActionDialog {...props} />
      </Suspense>
    </ErrorBoundary>
  );
}

export function openProjectAction(action: ProjectAction) {
  return openDialog(LoadedProjectActionDialog, { action });
}
```
