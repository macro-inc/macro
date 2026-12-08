# Tabs

Read when adding tabs to a view, a pane, or a form, or choosing between `Tabs` and `TabSelector`.

## Choose the component

- **DO** use `Tabs` (`@ui`) to switch a view, a section, or one of two to six short values that are all visible at once.
- **DO** use `TabSelector` (`Root`, `List`, `Tab`, `Panel`, `AddMenu`) when the tabs own panels or form a dynamic set the user adds to or renames.
- **DO** pass `wrap` to `Tabs` for preset chips in a form, so many options flow onto more lines.
- **DON'T** import `@kobalte/core/tabs` in a feature, render tabs as Buttons or a `ButtonGroup`.
- **DON'T** put tabs inside an action island (FE-61); read [control roles](control-roles.md).
- **DON'T** use underline tabs; the Fig editor's panel tabs and the mobile share sheet's `UnderlineTabs` are the only exceptions.

## Look

- **DO** keep in-page tabs on the grouped pill frame, the default `variant="grouped"`: a flat track with an inset selected pill (FE-64).
- **DON'T** add raised edges, gradients, or shadows to tabs.
- **DO** set `touch` to the treatment the surface uses on touch: `pill`, `inset`, `segmented`, `pills`, or `grouped` (FE-65).
- **DO** size view tabs to their bar: `size="sm"` in a detail header.
- **DO** collapse to `iconOnly` when the bar narrows; each label becomes a tooltip, and options without an icon keep their label.
- **DON'T** scroll or wrap a header tab row: past `iconOnly`, switch to a `Dropdown` or `Select`, or a `MobileDrawer` selector on touch.
- **DO** use `class` on `Tabs` only for placement (margins, width, alignment); never restyle the options.
- The Agents composer's Auto, Chat, and Code switch uses the grouped pill on desktop and in the phone drawer; Home keeps its `variant="track"` tabs.

## Keyboard

A pane's top-bar view tabs take Tab, Shift+Tab, and 1–9 through `useViewTabHotkeys` (`@app/components/view-shell`), which acts only while those tabs are on screen and the keyboard is on their pane.

- **DO** call it beside the `Tabs`, with the tabs element, the split scope from `splitRootScope(panel)`, the option ids, the active id, a setter, and a label for each id.
- **DON'T** bind Tab anywhere else in the view, including sidebar navigation.

```tsx
const panel = useSplitPanel();
let tabs: HTMLElement | undefined;
if (panel)
  useViewTabHotkeys({
    scopeId: splitRootScope(panel),
    tabs: () => tabs,
    ids: () => ['overview', 'changes'] as const,
    activeId: active,
    setActiveId: select,
    label: (id) => (id === 'overview' ? t('prPage.overview') : t('prPage.changes')),
  });

return (
  <Tabs
    ref={(element) => (tabs = element)}
    aria-label={t('prPage.sections')}
    value={active()}
    onChange={select}
    size="sm"
    touch="pill"
    options={[
      { value: 'overview', label: t('prPage.overview') },
      { value: 'changes', label: t('prPage.changes') },
    ]}
  />
);
```
