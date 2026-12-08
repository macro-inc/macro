# Labels outside JSX

Read when a translated label lives in a module constant, a config object, a hotkey, persisted state, or a toast.

A value computed once stays in whatever language was loaded at that moment; when the language changes or finishes loading, only labels that call `t` again follow it.

## Call `t` where the label is read

- **DO** call `t` where the label renders: in JSX, a memo, or a function the renderer calls.
- **DO** give hotkey descriptions as functions: `description: () => t('commandMenu.closeSearch')`.
- **DO** write a label in a module-level object as a getter, `get label() { return t(...) }`, so each read calls `t`.
- **DON'T** store a translated string in a module constant, a signal or store initialized once, or persisted state.
- **DON'T** compare, persist, or send a translated label; keep an English id for that, or derive it with `inEnglish` as the [overview](overview.md) shows.

```ts
import { t } from '@app/lib/i18n';

export const EMAIL_TAB_LABELS = {
  get important() {
    return t('viewMenus.signal'); // ✅ re-read on every access
  },
  // …
} as const satisfies Record<EmailTab, string>;

export const EMAIL_TABS: readonly EmailTabItem[] = EMAIL_TAB_IDS.map((id) => ({
  id, // stays English: used in URLs and comparisons
  get label() {
    return EMAIL_TAB_LABELS[id];
  },
}));
```

```ts
// ❌ frozen in the language at import time
export const EMAIL_TAB_LABELS = { important: t('viewMenus.signal') };
```

## Toasts

`toast.custom` keeps its config object for the toast's whole life, so a string read at creation never updates.

- **DO** give `title`, `dismissLabel`, and each action `label` as getters.
- **DO** leave `content` as a render function; it already calls `t` on render.
- **DON'T** pass `t(...)` results as plain properties of the config.

```tsx
toast.custom(
  {
    get title() {
      return t('notificationsInbox.promptTitle');
    },
    get dismissLabel() {
      return t('notificationsInbox.promptNotNow');
    },
    content: () => <div class="text-xs text-ink-extra-muted">{t('notificationsInbox.promptContent')}</div>,
    actions: [
      {
        get label() {
          return t('notificationsInbox.promptAction');
        },
        onClick: async () => { /* … */ },
      },
    ],
  },
  { persistent: true /* … */ }
);
```
