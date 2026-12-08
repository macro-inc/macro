# Control roles

Read when choosing which component renders a control, field, overlay, card, or loading state.

Pick the component for the role from this table and extend it rather than adding a second component for the same role (FE-60).

| Role | Use | Never |
| --- | --- | --- |
| Switch a view, section, or one of a few values | `Tabs` (`wrap` for preset chips in forms) | Buttons, a `ButtonGroup`, or an island acting as tabs |
| Tabs owning panels or a dynamic set (add, rename) | `TabSelector` (`Root`, `List`, `Tab`, `Panel`, `AddMenu`) | `@kobalte/core/tabs` in a feature |
| Related header actions | `HeaderActionGroup` | A hand-built bordered row |
| One on/off toggle, icon-only layout choice | `Button` with `aria-pressed` | A custom active tint |
| Many options, or header tabs that no longer fit | `Tabs iconOnly` first, then `Dropdown` / `Select` (`MobileDrawer` on touch) | Scrolling or wrapping a header tab row |
| Create, search in a collection header | `ViewCreateButton`, `ListHeaderSearch` | One-off New or search buttons |
| Mobile chrome row action | `Button variant="ghost" finish="island"` (FE-75 (design-system)) | Fill or size on `class`; a tab pill as a button |
| Text entry, search | `Input`, `InputGroup`, `SearchBar`, `settings-input` | Raw `<input>` with own border or focus color |
| Several short values, suggested or typed | `ChipCombobox`; message recipients `RecipientSelector` | Comma-separated `Input` |
| Menu, popover, floating toolbar, editor panel | `Dropdown`, `Toolbar`, or `menu-surface` on the overlay root | Own fill, border, shadow; `bg-menu-glass` |
| Dialog | `Dialog`, or `elevated-surface` on a custom dialog root | `bg-dialog`/`bg-surface` with own radius and shadow |
| Card on a page, message, or document | `Card variant="raised"` + `Card.Header`/`Body`/`Footer`; main action `secondary`, rest `ghost` | Default `outlined` Card, `rounded-xl border bg-panel` frame, `primary` inside |
| Card in agent chat or dialog | `Card variant="filled" depth={3}`, `Item` in `Card.Header`; nested block `Card variant="filled" offset={1}` | Hand-built frame, tiles, pills, `primary` inside |
| Content loading, view skeleton | `Skeleton` (`@ui`); `ViewSkeleton` with tabs and `controls` | `animate-pulse` boxes, "Loading…" text, content spinners |
| Action pending | `Button loading`, `Spinner` | Ad-hoc `animate-spin` glyphs |
| Notification | `toast` (`@core/component/Toast/Toast`) | A second toast service |

The two documented exceptions are the Fig editor's panel tabs and the mobile share sheet's `UnderlineTabs`.

## Tabs navigate, islands act

- **DO** import tabs only from `@ui` (`Tabs`, `TabSelector`).
- **DON'T** put `Tabs` or `TabSelector` inside a `HeaderActionGroup` or `ButtonGroup` (FE-61).
- **DON'T** render a tab as a `Button`, or restyle Buttons to look like tabs (FE-64).
- **DO** mark an action toggle with `aria-pressed` and a disclosure trigger with `aria-expanded`; the component owns how each state looks.

## Fields and chips

- **DO** render single-line inputs as pills at control heights: `Input`, `InputGroup`, `SearchBar`, `settings-input` (FE-66).
- **DO** make filter chips pills on the same frame: the `edge-button` border, the control fill, and `overlay-*` hovers.
- **DON'T** hover a chip or field with a raw `ink/5` tint.

## Cards

```tsx
// ✅ card on a page: raised, one secondary main action, the rest ghost
<Card variant="raised">
  <Card.Header>{title}</Card.Header>
  <Card.Body>{summary}</Card.Body>
  <Card.Footer class="justify-end">
    <Button variant="ghost">{t('common.dismiss')}</Button>
    <Button variant="secondary">{t('common.open')}</Button>
  </Card.Footer>
</Card>

// ❌ <div class="rounded-xl border bg-panel p-4"> … <Button>Open</Button> (primary inside a card)
```
