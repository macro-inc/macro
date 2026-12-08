# Legacy blocks

Read when changing a block (`src/features/block-<name>/`), its `definition.ts`, or its `<name>-block.tsx` adapter, or when shared code needs something a block provides.

Blocks are legacy: behavior lives in the feature layers, and the block is a thin adapter around them (FE-47).

## Block files

- **DO** keep `definition.ts` to registration and lazy loading: `defineBlock` with a name, accepted types, a lazy component, a loading fallback, and `load`.
- **DO** make the `<name>-block.tsx` adapter the one file that reads block state, and read it once.
- **DO** put behavior in the feature's `core/`, `queries/`, `primitives/`, `components/`, and `views/`.
- **DON'T** add block-level abstractions; move logic out of blocks when you touch it.

```ts
export const definition = defineBlock({
  name: 'video',
  description: 'block for video file types',
  component: lazy(() => import('./video-block')),
  loading: VideoSkeleton,
  accepted: VIDEO_MIMES,
  async load(source, intent) { /* … */ },
});
```

## The adapter reads block state once (FE-34)

- **DO** read `useBlockId`, permission signals, and block data in the adapter and pass plain values or accessors into a feature context or props.
- **DON'T** add a `useBlock*` or `createBlock*` call, or a block-scoped signal, store, memo, resource, or permission dependency, anywhere below the adapter.
- **DON'T** wrap a component in `<Block>` to satisfy a missing dependency; descendants must mount without a block.
- **DO** give shared code that needs a host capability (identity, permissions, state, an owner) that capability through the owning surface's context or props, never through `BlockContext`.

```tsx
export default function BlockVideo() {
  const documentId = useBlockId();
  const canComment = useCanComment();
  const isOwner = useIsDocumentOwner();
  return (
    <DocumentBlockContainer loadingFallback={<VideoSkeleton />}>
      {/* … header and side panel */}
      <MacroVideoReview
        documentId={documentId}
        videoUrl={blockData()?.videoUrl}
        canComment={canComment()}
        canModerate={isOwner()}
      />
    </DocumentBlockContainer>
  );
}
```

## Mobile and desktop

- **DO** treat the block adapter as the entry for platform views: it holds the one device switch between the desktop and mobile header or view.

```tsx
<Show when={isTouchDevice()} fallback={<VideoHeader />}>
  <MobileVideoHeader />
</Show>
```

Not for block editors and composers: read [composer, editor, block](../walkthroughs/composer-editor-block.md).
