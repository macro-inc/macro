# Bars and headers

Read when building or changing a view's top bar, a detail or list header, a split header, or a mobile chrome row.

## One desktop row

A desktop header is one row: title or breadcrumbs, then view tabs, on the left; islands of related actions on the right, 8px apart (FE-62).

- **DO** keep filter, sort, group, and download controls in that row; never add a second toolbar row.
- **DO** show only active filter chips below a header; the Drive view's filter and Ask AI row is the one exception.
- **DO** build collection headers with `ListHeader`: filters, view options, `ViewCreateButton`, then an expandable `ListHeaderSearch`.
- **DO** keep one height across the right side of a bar.

| Header | Controls |
| --- | --- |
| Detail header (one item); its view tabs are `Tabs size="sm"` | `sm` / `icon-sm` (28px) |
| List header (any header with New or Search) | `md` / `icon-md` (32px) |
| Bar whose tabs are a 32px `TabSelector` | `md` / `icon-md` |
| Desktop view-sidebar header (search, close, collapse) | `icon-xs` (24px), 16px glyphs |

## Islands

- **DO** group related actions in a `HeaderActionGroup` with a `label`; it renders the secondary raised frame on desktop and no frame on touch, and renders nothing when it has no actions.
- **DO** order detail-header islands: entity actions, sharing, navigation, detail toggle.
- **DO** keep sharing, item navigation, and detail or view toggles in separate groups.
- **DO** pass `grouped` to a labelled action that sits outside an island (`HeaderActionButton`, `ChatWithAgentButton`, 32px) and put it in a `HeaderActionGroup` when it is in a detail header.
- **DO** keep a split button (a `ButtonGroup` with a menu trigger) as its own island, never nested in another, including through `SidePanel.HeaderActions` (FE-61).
- **DON'T** add borders, shadows, or backgrounds to the Buttons inside an island; tabs never go in one (read [control roles](control-roles.md)).

```tsx
// ✅ detail header: tabs on the left at sm; islands on the right, 8px apart
<Tabs
  aria-label="Channel sections"
  size="sm"
  touch="inset"
  options={isCollapsed() ? withChannelTabIcons(tabs()) : tabs()}
  iconOnly={isCollapsed()}
  value={activeTab()}
  onChange={setActiveTab}
/>
<div class="header-actions ml-auto flex shrink-0 items-center gap-2 touch:gap-1">
  <HeaderActionGroup label={t('teammateSidebar.panes')}>
    <TeammateSidebarToggle grouped />
  </HeaderActionGroup>
</div>
```

## Narrow panes

- **DO** collapse labels as a pane narrows: `Tabs iconOnly` first, then a menu.
- **DO** decide each step with `createLabelCollapse` (`@core/signal/create-label-collapse`) or the split header's `PriorityCollapse`; never add a new measurement.
- **DO** keep tooltips on every control that loses its label.
- In a split header 600px or narrower, New drops its label and keeps its icon, its caret when it opens a menu, its accessible name, and its tooltip.
- **DO** let an open search field narrow to its 96px minimum before the header's actions push its end and close button out of view; check a narrowed pane with the field open.
- **DO** pass `size="md"` to `SplitHeaderRight` when a block's split header is 32px, so its previous/next island matches.

## Touch headers

- **DO** give a new touch header Back, the title (tapping it opens the title menu), and Info, with every other action in the title menu.
- **DO** list every island a touch header shows in its view's mobile view.
- **DO** render each mobile chrome row action as `Button variant="ghost" finish="island"` with a 24px glyph: 40px, square for `icon-*` sizes and padded for a labelled one such as a filter count (FE-75 (design-system)).
- The island finish covers the sidebar toggle, filters, search, clear, and Calendar's Today; the row's tabs stay pills.
- **DO** keep low-emphasis touch header actions borderless, with their hover and pressed states.
- **DO** check touch top bars with a nonzero safe area at phone and tablet widths.
- **DON'T** add the safe-area inset again to content nested below an in-flow header that already clears it.

## Keyboard

- **DO** give a pane's top-bar view tabs Tab, Shift+Tab, and 1–9 through `useViewTabHotkeys`, registered beside the `Tabs`.
- **DON'T** bind Tab anywhere else in a view; sidebar navigation (views, folders, scopes) is not tabs and takes no Tab or number keys.
- Tabs atop a list that is itself the sidebar are that pane's top bar.

Not for the tab component itself: read [tabs](tabs.md).
