# Side panel

Read when adding a details panel to a view or block, or adding a section to an existing one.

`SidePanel` (`@components/app/side-panel`) decides where the panel goes at each width; hosts only wrap their content in `SidePanel.Layout` and register sections.

## Placement

- Narrow means `isMobile()` or a pane narrower than 1224px; the pane's width counts, not the window's.
- Wide desktop docks the panel beside the content as a resizable panel.
- Narrow desktop overlays the content (`absolute inset-0 … bg-surface`) with a ghost "Back to content" button above the sections.
- Touch opens the panel as a bottom `MobileDrawer`.
- **DON'T** move sections into the page for narrow layouts; details stay in the panel at every width.

## Host options

- `floating` renders the panel over the content instead of reserving horizontal space.
- `besideWhenWide` opens a floating panel beside the content when the pane has room; narrow panes and touch stay closed until the toggle.
- `defaultOpen` and `persistKey` set and remember whether the panel starts open.
- **DO** set a host-specific dock width with `dockedWidth`; **DON'T** change the shared default or floating width.

## Toggle

- The header toggle ("Show details" / "Hide details", with an unseen-item count) renders at every width; touch shows it as an Info island.
- `SidePanel.Layout` renders it unless `headerToggle={false}`; place it yourself with `SidePanel.Toggle`, for example in `ViewShell.TopBarActions`.

## Sections

- **DO** register each section with `SidePanel.Section` (`id`, `title`, `order`, `defaultOpen`) from anywhere under the layout.
- **DO** order sections with one shared order map per host, not literal numbers scattered across files.
- **DO** lay out label and value rows with `SidePanel.Grid` and `SidePanel.Row`.

```tsx
export function RecordLayout(props: ParentProps<{ headerToggle?: boolean }>) {
  return (
    <SidePanel.Layout headerToggle={props.headerToggle} floating besideWhenWide defaultOpen={false}>
      {props.children}
    </SidePanel.Layout>
  );
}

// Anywhere under the layout:
<SidePanel.Section id="crm-record-details" title="Record details" order={RECORD_PANEL_ORDER.details} defaultOpen>
  <SidePanel.Grid class="auto-rows-[minmax(1.75rem,auto)] gap-y-1">
    <SidePanel.Row label="Name">
      <span class="min-w-0 wrap-break-word">{props.company?.name ?? '—'}</span>
    </SidePanel.Row>
  </SidePanel.Grid>
</SidePanel.Section>
```
