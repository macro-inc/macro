# Loading states

Read when content loads (a view, pane, list, preview, menu body, chip, or paginated tail) or an action is pending.

## Content loading uses Skeleton

Content loading is a `Skeleton` (`@ui`) composed to the loaded layout at the same height, never text, spinners, or custom fills (FE-68).

- **DO** give every `<Suspense>` a `fallback`; use `fallback={null}` only for invisible backstops.
- **DO** wrap the content that changes, never the chrome around it.
- **DON'T** re-skeleton an area a parent boundary already drew.
- **DO** place the skeleton at the loaded content's position and size, menus and pickers included.
- **DON'T** show "Loading…" text, `animate-pulse` boxes, or a spinner for content.

```tsx
// ✅ preset at the loaded shape, translated label
<Suspense fallback={<Skeleton.List label={t('common.loading')} variant="entity" />}>
  <TaskList />
</Suspense>

// ❌ <Suspense fallback={<div class="animate-pulse h-40" />}>
```

## Root, atoms, and presets

- `Skeleton.Root` is the one live region: it requires a `label` and carries `role="status"`.
- A Root stays invisible for 150 ms (`delay`), then fades in, and appears at once when it replaces another Root that was already shown.
- **DO** pass `delay={0}` only for route frames that draw real chrome.
- Atoms (`Line`, `Text`, `Circle`, `Box`) render only inside a Root.
- Presets (`Row`, `List`, `Pane`, `Table`, `Board`, `DocPage`, `EditorFrame`, `Media`, `Chip`, `Section`, `Breadcrumb`, `CalendarGrid`) open their own Root when given a `label`.
- **DO** compose atoms in a local `<name>-skeleton.tsx` when no preset fits, with no fill or animation of its own.

```tsx
export function PsdSkeleton() {
  return (
    <Skeleton.Root label="Opening document" class="absolute inset-0 flex items-center justify-center p-8">
      <Skeleton.Box aspect="4/3" class="w-[min(80%,720px)]" />
    </Skeleton.Root>
  );
}
```

## View skeletons

- **DO** build a view's loading frame from `ViewSkeleton` (`@app/components/view-shell/ViewSkeleton`) with the view's title, tabs, and `controls`, so the frame matches the loaded header.

```tsx
export function ReviewsViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="reviews">
      <ViewSkeleton.Sidebar title="Reviews" createLabel="New" />
      <ViewSkeleton.Main
        title="Involves me"
        tabs={['• Open', '• Closed', '• All']}
        controls={[1, 2, 1, '+ New ⌄', 1]}
        searchPlaceholder="Search reviews"
      />
    </ViewSkeleton.Root>
  );
}
```

## Action states

Only actions show progress, and only on the control that started them.

- **DO** use `Button loading` or `Spinner` for a pending action; a verb label such as "Saving…" appears only on that Button.
- **DO** use `TextShimmer` or `WorkingLine` for AI streaming, determinate progress for uploads and imports, and pull-to-refresh where the surface supports it.
- **DON'T** spin anything but `Spinner` with `animate-spin`.

## Lint exceptions

The rules `tsx-suspense-needs-fallback`, `tsx-no-loading-text`, `tsx-no-content-spinner`, `tsx-skeleton-shimmer`, and `tsx-animate-spin-only-in-spinner` enforce this page.
An exception goes in that rule's `ignores` list with a reason.
