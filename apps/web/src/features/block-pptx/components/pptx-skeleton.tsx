import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

const SLIDES = Array.from({ length: 5 }, (_, i) => i);

/** The presentation editor before it opens: ribbon, slide rail, stage, status bar. */
export function PptxSkeleton() {
  return (
    <Skeleton.EditorFrame
      label="Opening presentation"
      class="bg-page"
      top={<Skeleton.Box radius="sm" class="h-10 w-full" />}
      left={
        <For each={SLIDES}>
          {() => <Skeleton.Box aspect="16/9" radius="sm" class="w-40" />}
        </For>
      }
      canvas={<Skeleton.Box aspect="16/9" class="w-[min(80%,960px)]" />}
      bottom={<Skeleton.Line size="xs" width="1/4" />}
    />
  );
}

/** The slide stage while the deck's outline and scale resolve. */
export function PptxStageSkeleton() {
  return (
    <Skeleton.Root
      label="Opening presentation"
      class="flex w-[min(80vw,960px)] items-center justify-center"
    >
      <Skeleton.Box aspect="16/9" class="w-full" />
    </Skeleton.Root>
  );
}
