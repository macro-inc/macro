# CSS selectors

Read when writing a selector or Tailwind variant that reaches descendants, siblings, or text highlights, or when the build fails on a costly selector.

A whole-page restyle (theme switch, a custom property written on `<html>`) re-tests every selector against every element.
The build fails on selectors that every element pays for during that restyle.

## Two costly kinds

- **Universal highlight pseudo-elements** (`::selection`, `::target-text`, `::highlight()`, …) with no element in front match on every element.
- **Walks to the root**: a descendant or `~` combinator whose left side Chrome's ancestor filter can't use to skip elements.
- Chrome's ancestor filter sees only ancestor ids, classes, attributes, and tags written outside `:is()`/`:where()` lists.
- `html`, `body`, and `:root` are ancestors of everything, so they filter nothing.

```css
/* ❌ flagged */
::selection
:root ::selection
:where(.a, .b) *
:where(.a *)
:is(.a *)
html[data-touch-device="true"] *
body *
.a ~ *

/* ✅ allowed */
:root::selection
.no-highlight-inheritance ::selection
.md *
:where(.md) *
[data-invert] *
#modal *
```

## Highlight colors

- **DO** set a highlight pseudo-element on the element that owns the color; Chrome's highlight inheritance passes it to descendants.
- **DO** restart the tint on the root of any subtree that redefines `--color-ink` (for example `.fig-editor-theme::selection`).
- **DO** use the `selection-root` utility when the ink varies per element (`currentColor`); it scopes the per-element tint to that subtree.
- **DON'T** write a bare `::selection` or `:root ::selection`.

```css
/* Selection tint on the subtrees that define --color-ink */
:root::selection,
[data-theme-light]::selection,
[data-invert]::selection,
.no-highlight-inheritance ::selection {
  background-color: oklch(from var(--color-ink) l c h / 0.1);
}
```

## Descendant and sibling selectors

- **DO** put a real ancestor class outside any `:is()`/`:where()` list, so the filter can skip elements outside it.
- **DON'T** scope a walk with a class that only ever sits on `<html>` or `<body>` (`.tauri-ios *`): it passes the check but filters nothing, so write `html` and restructure the rule instead.
- **DON'T** add a selector to `ALLOWED_COSTLY_SELECTORS` (in `scripts/costly-selectors.ts`) unless the rule must reach every element; give the reason in the entry.

## Tailwind variants

- `[&_*]:` compiles to `.cls *`, which the filter handles.
- `**:` compiles to `:is(.cls *)`, which Chrome tests from every element.
- `**:` is fine only when the variant also narrows the subject, as in `**:[[contenteditable]]:`.

```tsx
// ✅ `[&_*]:` rather than `**:`, whose `:is(& *)` Chrome tests against every element
<div class="pointer-events-none [&_*]:pointer-events-none! min-w-0 flex-1 truncate">
```
