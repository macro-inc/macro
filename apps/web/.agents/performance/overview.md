# Performance

Read when a view, list, or interaction is slow, or before building a long list or a new hot path.

Not for lazy loading and route chunks: read [startup bundle](startup-bundle.md).
Not for selectors that slow whole-page restyles: read [CSS selectors](css-selectors.md).

## Measure first

- **DO** profile locally with the Chrome DevTools Performance panel on the running app ([debugging](../debugging/overview.md)).
- **DO** use the `perf-investigation` skill for production: it ranks Datadog traces by flow, platform, OS, and version.
- **DO** instrument a new flow or hot path in the same change (`instrumentation` skill), or it never shows up in those traces.
- **DON'T** optimize from a guess: name the slow span or the long task before changing code.

## Long lists

- **DO** virtualize any list that can grow past a screenful with `virtua` (FE-45).
- **DON'T** hand-roll windowing or render every row and hide the offscreen ones.

```tsx
import { Virtualizer } from 'virtua/solid';

const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();
// …
<Scroll aria-label="Participants list" scrollRef={setScrollRoot}>
  <Virtualizer data={props.participants()} scrollRef={scrollRoot()} startMargin={4}>
    {(participant) => <ParticipantsListItem participant={participant} />}
  </Virtualizer>
</Scroll>
```

## Rows reserve their final size

A virtual list measures each row once it renders, so a row that grows after first paint shifts everything below it and throws off the scroll position.

- **DO** give media its box on first paint: `width`/`height` attributes or `aspect-ratio`.
- **DO** make a loading placeholder the same height as the loaded row: compute the box in one function that both the row and its placeholder call.
- **DO** fall back to the largest box the row can take when the item carries no size, never the spinner's size.

```tsx
// One box for the loaded tile and its placeholder, so nothing moves when the file arrives.
function messageImageBox(item: MediaItem | undefined, large: boolean) {
  const maxWidth = large ? SINGLE_IMAGE_MAX_WIDTH : MESSAGE_GALLERY_IMAGE_MAX_WIDTH;
  const maxHeight = large ? SINGLE_IMAGE_MAX_HEIGHT : MESSAGE_GALLERY_IMAGE_MAX_HEIGHT;
  return (
    constrainImageDimensions(item?.width ?? undefined, item?.height ?? undefined, maxWidth, maxHeight) ?? {
      width: Math.min(maxWidth, maxHeight),
      height: Math.min(maxWidth, maxHeight),
    }
  );
}

function MessageImagePlaceholder(props: { large: boolean }) {
  const box = () => messageImageBox(undefined, props.large);
  return (
    <div class="w-full" style={{ 'aspect-ratio': `${box().width} / ${box().height}`, 'max-width': `${box().width}px` }} />
  );
}
```

- Editor decorators inside message rows follow the same rule: media decorators render `MediaLoadingPlaceholder`, and a `LazyDecorator` placeholder matches the rendered height ([composers](../ui-components/composers.md)).

## Large query results

- **DO** read a whole large query result (thousands of rows, or rows with nested arrays) through `unwrap(query.data)` from `solid-js/store`, or `querySnapshot(query.data)` for a `reconcile` query, when you walk all of it (FE-75 (solid)).
- **DON'T** walk the store proxy in a tracked scope: each field read creates a signal, which can cost several times the list's own memory.
- Details and examples: [memo identity](../solid/memo-identity.md).
