# Translated UI text

Read when adding or changing user-visible text, or formatting a date, number, or list for display.

The app shows each person's interface language (theirs, else their team's, else their browser's, else English), so a hard-coded string stays English for everyone.

Not for counts in text: read [plurals](plurals.md).
Not for labels built in module constants, hotkeys, or toasts: read [labels outside JSX](labels-outside-jsx.md).

## Translate every visible string

- **DO** render user-visible text with `t('<namespace>.<key>')` from `@app/lib/i18n`.
- **DO** translate every menu, navigation, and command label, and all text in new UI: pages, dialogs, settings, toasts, empty states, placeholders, and `aria-label`s.
- **DON'T** write a literal menu-item label; CI fails it (ast-grep `tsx-menu-label-translated`).
- **DO** interpolate with `{{name}}` placeholders: `t('nav.goTo', { label })`.
- **DON'T** build a message by concatenation or a template literal around `t` calls.
- **DO** pass numbers as numbers; `t` writes them for the locale (`1.234` in German).
- **DON'T** translate ids, persistence keys, or anything compared in logic; they stay English.
- **DO** give library parts with English defaults their text from `t`: corvu's `Drawer.Close` is named "close" unless given an `aria-label` (`aria-label=""` lets its visible text name it), and FullCalendar's "more" link reads English unless configured.
- **DO** size menus for long labels (German, Finnish) and CJK with `min-w-*` and a `max-w-*` cap, not a fixed `w-*`.
- **DON'T** reach for `truncate` on a label except as the last resort.

## Add a message

- **DO** put English messages in `src/lib/i18n/locales/en/<namespace>.ts`, one default export per namespace.
- **DO** name keys in `camelCase` and group them with comments.
- **DO** import and list a new namespace file in `src/lib/i18n/locales/en.ts`; its key is the camelCase file name (`teammate-sidebar.ts` becomes `teammateSidebar`).
- **DON'T** add the key to other languages: they are partial dictionaries, and a missing key falls back to English.
- **DO** change only the English; the `update-translations` skill translates new and changed messages later, and `bun run i18n:status` lists them.
- **DO**, if you translate in the same change, follow `src/lib/i18n/glossary.md` and run `bun run i18n:status --accept <language>` for each language you finish.

`t` is typed by the English catalog (`TranslationKey`), so a typo or missing key fails `tsc`.

```ts
// src/lib/i18n/locales/en/calendar.ts
export default {
  // Team events
  teamNoDuration: '{{date}} · No duration',
  teamRange: '{{start}} – {{end}}',
  // …
};
```

```tsx
import { formatLocale, t } from '@app/lib/i18n';

const format = new Intl.DateTimeFormat(formatLocale(), { dateStyle: 'medium' /* … */ });
const range = { start: format.format(start), end: format.format(end) };
return t('calendar.teamRange', range); // ✅ placeholders, not `${start} – ${end}`
```

## Format dates, numbers, and lists

`formatLocale()` returns the browser locale when it matches the interface language, keeping its region (`en-GB` dates, `de-AT` numbers), else the interface language.

- **DO** pass `formatLocale()` to every `Intl.*` formatter and `toLocale*String` call on a translated surface.
- **DON'T** leave the locale out (it follows the browser, not the interface) or hard-code one.
- **DON'T** change the locale of untranslated surfaces or of text sent elsewhere (emails, exports, agent prompts) until they are translated.

```ts
props.participantCount.toLocaleString(formatLocale());
new Intl.ListFormat(formatLocale(), { type: 'disjunction' }).format(names);
```

## Translated and untranslated surfaces

Most page content, and the slides, canvas, spreadsheet, and database editors, are not translated yet.

- **DO** translate an untranslated surface all at once or not at all.
- **DO** list every surface that renders a message before translating it (`rg "'<namespace>.<key>'" src`), and give an untranslated surface its own key.
- **DO** use `inEnglish(read)` for values derived from a translated label that must not depend on language (keys, persisted ids, analytics); every `t` inside `read` answers in English.
- **DO** use `inEnglishWhen(english, read)` when one component serves both a translated and a not-yet-translated surface; the host passes `english`.
- **DO** use `showInEnglish(on)` only for a page that lets its reader switch to English (public booking pages), and turn it off when the page closes; it does not change the person's own language.

```tsx
import { inEnglish, inEnglishWhen, t } from '@app/lib/i18n';

// A command's stable key, the same in every language.
const key = inEnglish(() => command.description());

// One dialog, rendered by a translated and an untranslated host.
const say = (read: () => string) => inEnglishWhen(props.english, read);
// …
<h2>{say(() => t('calendar.turnOffTitle'))}</h2>
```

## Check

- From `apps/web`, run `bun run test -- src/lib/i18n`.
- When a menu's width or a translation changed, also run `bunx playwright test --config tests/ui/i18n/playwright.config.ts`.
