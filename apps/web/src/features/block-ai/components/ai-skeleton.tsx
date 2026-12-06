import { Skeleton, type SkeletonWidth } from '@ui';
import { For } from 'solid-js';

const TOOLS = Array.from({ length: 8 }, (_, i) => i);
const LAYERS: readonly SkeletonWidth[] = [128, 96, 144, 112, 80];

/** The Illustrator editor before it opens: tools, layers, artboard, properties. */
export function AiSkeleton() {
  return (
    <div class="size-full bg-page" data-testid="ai-opening">
      <Skeleton.EditorFrame
        label="Opening Illustrator file"
        top={
          <For each={TOOLS}>
            {() => <Skeleton.Box radius="sm" class="size-7" />}
          </For>
        }
        left={
          <span class="flex w-56 flex-col gap-3">
            <Skeleton.Line size="xs" width={48} />
            <For each={LAYERS}>
              {(width) => (
                <span class="flex items-center gap-2">
                  <Skeleton.Box radius="sm" class="size-6" />
                  <Skeleton.Line size="xs" width={width} />
                </span>
              )}
            </For>
          </span>
        }
        canvas={<Skeleton.Box aspect="4/3" class="w-[min(80%,720px)]" />}
        right={
          <span class="flex w-60 flex-col gap-3">
            <Skeleton.Line size="xs" width={64} />
            <Skeleton.Box radius="sm" class="h-7 w-full" />
            <Skeleton.Box radius="sm" class="h-7 w-full" />
            <Skeleton.Line size="xs" width={48} />
            <Skeleton.Box radius="sm" class="h-7 w-full" />
          </span>
        }
      />
    </div>
  );
}
