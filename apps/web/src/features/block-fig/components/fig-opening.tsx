/** Keep the editor's geometry stable through download, sync and decoding. */
import './editor-theme.css';
import { Skeleton, type SkeletonWidth } from '@ui';
import { For } from 'solid-js';

const LAYER_WIDTHS: readonly SkeletonWidth[] = [128, 168, 112, 144, 96];

export function FigOpening() {
  return (
    <div
      class="fig-editor-theme relative size-full min-h-0 min-w-0 overflow-hidden bg-page text-ink-muted text-xs"
      data-testid="fig-opening"
    >
      <Skeleton.Root
        label="Opening design"
        class="flex size-full min-h-0 min-w-0"
      >
        <div class="flex w-[280px] shrink-0 flex-col border-edge-frame border-r bg-page">
          <div class="flex h-12 items-center px-4">
            <Skeleton.Line size="xs" width={112} />
          </div>
          <div class="flex h-10 items-center gap-4 border-edge-frame border-b px-4">
            <span>File</span>
            <span>Assets</span>
          </div>
          <div class="border-edge-frame border-b p-4">
            Pages
            <Skeleton.Box radius="sm" class="mt-4 h-7 w-full" />
          </div>
          <div class="flex flex-col gap-3 p-4">
            Layers
            <For each={LAYER_WIDTHS}>
              {(width) => <Skeleton.Line size="xs" width={width} />}
            </For>
          </div>
        </div>
        <div class="relative min-w-0 flex-1" data-testid="fig-opening-canvas">
          <FigLoadingStatus />
        </div>
        <div class="w-[240px] shrink-0 border-edge-frame border-l bg-page">
          <div class="h-12" />
          <div class="flex h-10 items-center gap-4 border-edge-frame border-b px-4">
            <span>Design</span>
            <span>Prototype</span>
          </div>
          <div class="flex flex-col gap-3 p-4">
            <Skeleton.Line size="xs" width={48} />
            <Skeleton.Box radius="sm" class="h-7 w-full" />
            <Skeleton.Box radius="sm" class="h-7 w-full" />
          </div>
        </div>
      </Skeleton.Root>
    </div>
  );
}

/** The canvas while a page paints: a frame placeholder, never a differently scaled image. */
export function FigLoadingStatus() {
  return (
    <div
      class="pointer-events-none absolute inset-0 flex items-center justify-center"
      data-testid="fig-loading-status"
    >
      <Skeleton.Root
        label="Opening design"
        class="flex w-full items-center justify-center p-12"
      >
        <Skeleton.Box aspect="4/3" radius="sm" class="w-full max-w-xl" />
      </Skeleton.Root>
    </div>
  );
}
