# Plurals

Read when a message's wording depends on a number (a count of items, people, or results).

A plural message is an object with one form per plural category of the language; `t` picks the form for `count` with `Intl.PluralRules` in the interface language.

## Write a plural message

- **DO** write one plural message for any wording that depends on a number: `{ one: 'Moved {{count}} item', other: 'Moved {{count}} items' }`.
- **DO** give every plural message an `other` form; English writes `one` and `other`.
- **DON'T** add `few` or `many` in English; translations add the categories their language needs (Polish and Russian use both), and a missing category falls back to `other`.
- **DON'T** keep separate singular and plural keys and pick one by count in code.
- **DO** make the message plural even when the English is the same for every count (`{ other: '{{count}} selected' }`), so languages that do change can.
- **DON'T** turn a plural message into a plain string later, or the reverse; a translation keeps the shape English gives it.

```ts
// src/lib/i18n/locales/en/mobile.ts
addTasksPartialFailure: {
  one: '{{count}} task could not be added. {{reason}}',
  other: '{{count}} tasks could not be added. {{reason}}',
},

// src/lib/i18n/locales/en/teammate-sidebar.ts: same English, still plural
waitingCount: { one: '{{count}} waiting', other: '{{count}} waiting' },
```

## Call a plural message

- **DO** pass `count` as a number; a `PluralKey` makes `count` a required parameter, so leaving it out fails `tsc`.
- **DON'T** format `count` yourself before passing it; `t` writes numbers for the locale.
- **DO** pass other placeholders alongside `count` in the same object.

```tsx
import { t } from '@app/lib/i18n';

{t('teammateSidebar.waitingCount', { count: access.pending().length })}

// ❌ picks between two keys and pre-formats the number
{count === 1 ? t('tasks.oneFailed') : t('tasks.manyFailed', { count: String(count) })}

// ✅ one plural key, number passed as a number
{t('mobile.addTasksPartialFailure', { count, reason })}
```
