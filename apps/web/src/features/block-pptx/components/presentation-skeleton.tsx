import { cn } from '@ui';
import { For } from 'solid-js';

/** Matches the editor's `STAGE_MARGIN` around a fitted slide. */
const STAGE_MARGIN = 32;
const RIBBON_TABS = [36, 40, 44, 52, 58, 64];
const RIBBON_GROUPS = [
  [56, 24, 24],
  [96, 24, 24, 24, 24],
  [72, 24, 24, 24],
  [64, 64],
];
const THUMBNAILS = 8;

function Bar(props: { class?: string; width?: number }) {
  return (
    <div
      class={cn('rounded-full bg-skeleton', props.class)}
      style={{ width: props.width ? `${props.width}px` : undefined }}
    />
  );
}

/**
 * The presentation editor while a deck opens, laid out exactly like it: the
 * ribbon (tab row and command row), the slide rail, the fitted slide, the
 * notes panel and the status bar. Shown in flow before the editor mounts and
 * over it until the first slide paints, so neither swap moves anything.
 */
export function PresentationSkeleton(props: {
  /** Slide height / width; 16:9 until the deck's size is known. */
  aspect?: number;
  class?: string;
}) {
  const aspect = () => props.aspect ?? 9 / 16;
  return (
    <div
      role="status"
      aria-busy="true"
      aria-label="Opening presentation"
      data-testid="pptx-loading"
      class={cn(
        'skeleton-shimmer flex size-full min-h-0 flex-col bg-page',
        props.class
      )}
    >
      <span class="sr-only">Opening presentation…</span>
      <div
        aria-hidden="true"
        data-part="ribbon"
        class="flex shrink-0 flex-col border-edge-muted border-b bg-panel"
      >
        <div class="flex h-8 items-center gap-5 px-4">
          <For each={RIBBON_TABS}>
            {(width) => <Bar class="h-2" width={width} />}
          </For>
        </div>
        <div class="flex h-10 items-center gap-4 overflow-hidden px-3">
          <For each={RIBBON_GROUPS}>
            {(group) => (
              <div class="flex shrink-0 items-center gap-1.5 border-edge-muted border-r pr-4 last:border-r-0">
                <For each={group}>
                  {(width) => <Bar class="h-6 rounded-md" width={width} />}
                </For>
              </div>
            )}
          </For>
        </div>
      </div>
      <div aria-hidden="true" class="flex min-h-0 flex-1">
        <div
          data-part="rail"
          class="flex h-full w-44 shrink-0 flex-col border-edge-muted border-r bg-panel"
        >
          <div class="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden p-2">
            <For each={Array.from({ length: THUMBNAILS }, (_, i) => i)}>
              {(i) => (
                <div class="flex shrink-0 gap-1.5">
                  <span class="flex w-4 shrink-0 justify-end pt-1.5">
                    <Bar class="h-2 w-2" />
                  </span>
                  <div
                    class="min-w-0 flex-1 rounded-sm border-2"
                    classList={{
                      'border-skeleton bg-page': i === 0,
                      'border-transparent bg-skeleton': i !== 0,
                    }}
                    style={{ 'aspect-ratio': `${1 / aspect()}` }}
                  />
                </div>
              )}
            </For>
          </div>
          <div class="border-edge-muted border-t p-2">
            <Bar class="h-7 w-full rounded-md" />
          </div>
        </div>
        <div class="flex min-w-0 flex-1 flex-col">
          <div
            class="flex min-h-0 flex-1 items-center justify-center bg-inset"
            style={{ 'container-type': 'size' }}
          >
            <div
              data-part="slide"
              class="flex shrink-0 flex-col items-center justify-center gap-[5%] bg-panel shadow-[0_1px_4px_rgba(0,0,0,0.25)]"
              style={{
                width: `max(0px, min(100cqw - ${2 * STAGE_MARGIN}px, (100cqh - ${2 * STAGE_MARGIN}px) * ${1 / aspect()}))`,
                'aspect-ratio': `${1 / aspect()}`,
              }}
            >
              <Bar class="h-[4.5%] w-1/2" />
              <Bar class="h-[3%] w-1/3" />
            </div>
          </div>
          <div
            data-part="notes"
            class="flex h-28 shrink-0 flex-col gap-2.5 border-edge-muted border-t bg-panel px-3 pt-2.5"
          >
            <Bar class="h-2 w-12" />
            <Bar class="h-2 w-48" />
          </div>
          <div
            data-part="status"
            class="flex h-6 shrink-0 items-center gap-3 border-edge-muted border-t bg-panel px-3"
          >
            <Bar class="h-2 w-20" />
            <span class="flex-1" />
            <Bar class="h-2 w-28" />
          </div>
        </div>
      </div>
    </div>
  );
}
