import { Skeleton, type SkeletonWidth } from '@ui';
import { For } from 'solid-js';

const MENUS: readonly SkeletonWidth[] = [28, 28, 36, 32, 40];
const TOOLS = Array.from({ length: 9 }, (_, i) => i);
const LAYERS: readonly SkeletonWidth[] = [112, 144, 96, 128, 104];

/** The Photoshop editor before it opens: menus, tools, canvas, layers. */
export function PsdSkeleton() {
  return (
    <div class="size-full bg-page" data-testid="psd-opening">
      <Skeleton.EditorFrame
        label="Opening document"
        top={
          <For each={MENUS}>
            {(width) => <Skeleton.Line size="xs" width={width} />}
          </For>
        }
        left={
          <For each={TOOLS}>
            {() => <Skeleton.Box radius="sm" class="size-7" />}
          </For>
        }
        canvas={<Skeleton.Box aspect="4/3" class="w-[min(80%,720px)]" />}
        right={
          <span class="flex w-68 flex-col gap-3">
            <Skeleton.Line size="xs" width={64} />
            <Skeleton.Box class="h-24 w-full" />
            <Skeleton.Line size="xs" width={48} />
            <For each={LAYERS}>
              {(width) => (
                <span class="flex items-center gap-2">
                  <Skeleton.Box radius="sm" class="size-8" />
                  <Skeleton.Line size="xs" width={width} />
                </span>
              )}
            </For>
          </span>
        }
      />
    </div>
  );
}

/** The canvas while the engine prepares it. */
export function PsdCanvasSkeleton() {
  return (
    <Skeleton.Root
      label="Opening document"
      class="pointer-events-none absolute inset-0 flex items-center justify-center p-8"
    >
      <Skeleton.Box aspect="4/3" class="w-[min(80%,720px)]" />
    </Skeleton.Root>
  );
}
