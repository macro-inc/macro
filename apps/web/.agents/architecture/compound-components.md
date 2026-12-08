# Compound components, providers, and parts

Read when building a component made of cooperating parts (`X.Root`, `X.Item`), or a surface that more than one host (a block and a view) renders with its own chrome.

## Compound components

- **DO** give each compound component one context, provided by its `Root`.
- **DO** read that context in every part through a hook that throws outside `Root`, naming the component in the message.
- **DO** export the parts on the root with `Object.assign(Root, { … })`, so callers write `X.Root`, `X.Item`.
- **DON'T** let a part silently render nothing when it is used outside `Root`.
- **DON'T** split one compound component's state across several contexts.

```tsx
const ViewBreadcrumbsContext = createContext<ViewBreadcrumbsContextValue>();

function useViewBreadcrumbsContext() {
  const context = useContext(ViewBreadcrumbsContext);
  if (!context) {
    throw new Error('ViewBreadcrumbs items must be inside <ViewBreadcrumbs.Root>');
  }
  return context;
}

function Item<TMetadata = unknown>(props: ViewBreadcrumbsItemProps<TMetadata>) {
  const context = useViewBreadcrumbsContext();
  const state: ViewBreadcrumbsItemState = {
    isActive: () => context.value() === props.value,
    onSelect: () => context.onChange(props.value),
  };
  // …
}

export const ViewBreadcrumbs = Object.assign(Root, {
  Root, Button: BreadcrumbButton, ReturnButton, Item, Separator, Outlet,
});
```

The view mounts `Root` once, and its descendants place parts wherever they render:

```tsx
// the view
<ViewBreadcrumbs.Root value={value()} onChange={(next) => { /* … */ }}>
  {/* … */}
</ViewBreadcrumbs.Root>

// a header deep inside it
<ViewBreadcrumbs.Item value="email-view" metadata={{ type: 'email-view' }} order={0}>
  {(item) => (
    <ViewBreadcrumbs.Button isActive={item.isActive()} onClick={item.onSelect}>
      {/* … */}
    </ViewBreadcrumbs.Button>
  )}
</ViewBreadcrumbs.Item>
<ViewBreadcrumbs.Outlet aria-label="Email location" />
```

## Provider and parts for a shared surface

A surface that a block and a view both host is a provider plus parts, not one host component with many slot props.

- **DO** build the provider's context value from accessors, so parts stay reactive.
- **DO** let the provider create its own state unless the host passes one in (`state={state}`), so a host can share state with its own chrome.
- **DO** let each host compose its own header, side panel, and layout around the parts.
- **DON'T** add a slot prop or a mode flag to the surface for each host's chrome.
- **DON'T** reach into a legacy block from a part; the provider receives everything it needs.

```tsx
<MarkdownDocument documentId={props.documentId} kind={props.kind} state={state} /* … */>
  <HostedMarkdownHeader /* … */ onDuplicate={props.onDuplicate} onDelete={props.onDelete} />
  <SidePanel.Layout headerToggle={false} floating>
    {/* … */}
    <MarkdownDocumentContent hotkeyScope={panel.splitHotkeyScope} /* … */ />
  </SidePanel.Layout>
</MarkdownDocument>
```

Here `MarkdownDocument` provides a `MarkdownDocumentContextValue` (state from `createMarkdownDocumentState()` unless the host passes `state`), and `MarkdownDocumentContent` is a part that reads it with `useMarkdownDocument()`.
The block and the drive detail view each render this provider with different chrome.

Not for Kobalte-backed primitives such as menus or popovers: read [primitives](../ui-components/primitives.md).
