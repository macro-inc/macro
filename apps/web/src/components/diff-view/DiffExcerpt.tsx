import { useDiffViewWorkers } from '@app/components/diff-view/pierre/diff-workers';
import {
  needsLineWindowing,
  PierreFileDiff,
} from '@app/components/diff-view/pierre/PierreFileDiff';
import { createThemeType } from '@app/components/diff-view/pierre/theme';
import File from '@icon/system/regular/file.svg';
import { type FileDiffMetadata, Virtualizer } from '@pierre/diffs';
import { Button, Layer, Skeleton } from '@ui';
import { createSignal, onCleanup, onMount, Show } from 'solid-js';

/** The excerpt's scroll box height until it is expanded (`h-[216px]`). */
const COLLAPSED_HEIGHT = 216;

/** A single captured hunk, without a new patch request or comment gutter. */
export function DiffExcerpt(props: {
  context: {
    path: string;
    line: number;
    side?: 'additions' | 'deletions';
    long: boolean;
    diff: FileDiffMetadata;
  };
  showMore: string;
  showLess: string;
  onFile?: (path: string) => void;
}) {
  const themeType = createThemeType();
  const [expanded, setExpanded] = createSignal(false);
  // A long hunk, such as a large new file, renders only the rows inside the
  // excerpt's scroll box; expanded, the box shows and renders them all.
  const long = needsLineWindowing(props.context.diff);
  const virtualizer =
    typeof IntersectionObserver !== 'undefined' && long
      ? new Virtualizer()
      : undefined;
  // Such a hunk takes seconds to highlight, so a worker does it. The diff
  // mounts once the pool is ready, or without it if the pool failed; a short
  // hunk highlights at once on the main thread.
  const workers = long ? useDiffViewWorkers() : () => undefined;
  const pool = () => {
    const state = workers();
    return state?.kind === 'ready' ? state.pool : undefined;
  };
  let box!: HTMLDivElement;
  // The skeleton gives way to the diff inside this wrapper, which the
  // virtualizer watches for size changes.
  let content!: HTMLDivElement;
  onMount(() => virtualizer?.setup(box, content));
  onCleanup(() => virtualizer?.cleanUp());
  return (
    <Layer offset={1}>
      <div
        data-pager-swipe-ignore
        class="min-w-0 overflow-hidden rounded-lg bg-surface"
      >
        <div class="flex min-w-0 items-center justify-between gap-2 px-3 py-1.5">
          <Button
            type="button"
            variant="ghost"
            size="xs"
            class="min-w-0 gap-1"
            onClick={() => props.onFile?.(props.context.path)}
          >
            <File class="size-3 shrink-0" />
            <span class="truncate font-mono">
              {props.context.path}:{props.context.line}
            </span>
          </Button>
          <Show when={props.context.long}>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              aria-expanded={expanded()}
              onClick={() => setExpanded(!expanded())}
            >
              {expanded() ? props.showLess : props.showMore}
            </Button>
          </Show>
        </div>
        <div
          ref={box}
          class="overflow-y-auto"
          style={{
            'max-height': expanded() ? 'none' : `${COLLAPSED_HEIGHT}px`,
          }}
        >
          <div ref={content}>
            <Show
              when={workers()?.kind !== 'loading'}
              fallback={
                <Skeleton.Root
                  label={`Loading diff for ${props.context.path}`}
                  class="h-[216px] overflow-hidden px-4 py-3"
                >
                  <Skeleton.Text
                    lines={6}
                    size="xs"
                    widths={['3/4', '1/2', '2/3', '4/5', '2/5', '3/5']}
                  />
                </Skeleton.Root>
              }
            >
              <PierreFileDiff
                path={props.context.path}
                diff={props.context.diff}
                diffStyle="unified"
                themeType={themeType()}
                annotations={[]}
                renderAnnotation={() => undefined}
                selection={
                  props.context.side
                    ? {
                        path: props.context.path,
                        side: props.context.side,
                        lineNumber: props.context.line,
                        endLineNumber: props.context.line,
                      }
                    : undefined
                }
                hunkSeparators="simple"
                virtualizer={virtualizer}
                workers={pool()}
              />
            </Show>
          </div>
        </div>
      </div>
    </Layer>
  );
}
