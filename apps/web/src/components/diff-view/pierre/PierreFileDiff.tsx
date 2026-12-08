/**
 * One file's diff rendered by Pierre's vanilla `FileDiff`, with a host's
 * content hung under its lines and Pierre's gutter utility (the "+" that
 * appears on hover, draggable over a range) to pick lines for more.
 *
 * Pierre renders inside a shadow root but slots annotation content from
 * the light DOM, so the host's content is ordinary Solid markup mounted
 * with `render` into the elements Pierre asks for.
 *
 * Given a `virtualizer`, the diff is a `VirtualizedFileDiff`: Pierre renders
 * only the lines near the scroll viewport, and a file far from it keeps just
 * a placeholder of its estimated (then measured) height.
 *
 * Given `workers`, highlighting runs in a worker: the diff paints as plain
 * text, then repaints with the worker's tokens.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  DEFAULT_TOKENIZE_MAX_LENGTH,
  DIFFS_TAG_NAME,
  type DiffLineAnnotation,
  FileDiff,
  type FileDiffMetadata,
  type FileDiffOptions,
  type SelectedLineRange,
  VirtualizedFileDiff,
  type Virtualizer,
} from '@pierre/diffs';
import type { WorkerPoolManager } from '@pierre/diffs/worker';
import {
  createEffect,
  createMemo,
  getOwner,
  type JSX,
  on,
  onCleanup,
  onMount,
} from 'solid-js';
import { render } from 'solid-js/web';
import type { DiffStyle } from '../model/diff-file';
import type { LineAnnotation, LineRange } from '../model/lines';
import {
  PIERRE_APP_COLORS,
  PIERRE_LINE_DIFF_TYPE,
  PIERRE_STYLE_VARIABLES,
  type ThemeType,
} from './theme';

const DIFF_STYLE = { ...PIERRE_STYLE_VARIABLES, ...PIERRE_APP_COLORS };

/** Options that never change for the view's diffs. */
const BASE_OPTIONS = {
  diffIndicators: 'bars',
  // The file card renders its own header.
  disableFileHeader: true,
  overflow: 'wrap',
  hunkSeparators: 'line-info-basic',
  lineDiffType: PIERRE_LINE_DIFF_TYPE,
  expansionLineCount: 20,
  lineHoverHighlight: 'line',
} satisfies FileDiffOptions<string>;

// Pierre pins the gutter "+" to the number column's right edge, between the
// number and the code; on a lit line (a focused note, a code link) it stays
// shown, so both keep a small gap from it.
const GUTTER_UTILITY_CSS =
  '[data-line] { padding-inline-start: calc(1ch + 6px); } [data-column-number] { padding-inline-end: calc(1ch + 6px); }';

// Pierre tints a lit line by mixing its selection colour into the row; in dark
// mode the mix is strong enough to dim the code, so it is lighter there.
const LIT_LINE_CSS =
  '[data-line][data-selected-line] { --mix-selection-dark: 85%; }';

/** Diffs with more rows than this render only the rows near their viewport. */
const WINDOWED_ROW_COUNT = 500;

/** Whether a diff is long enough to render through a `virtualizer`. */
export function needsLineWindowing(diff: FileDiffMetadata) {
  return (
    diff.hunks.reduce((total, hunk) => total + hunk.unifiedLineCount, 0) >
    WINDOWED_ROW_COUNT
  );
}

// The pool caches a highlight by the diff's key and joins requests that share
// it. Each diff object gets its own key, so an excerpt cropped from a file
// never takes another crop's tokens, and a remount reuses its own.
const keyedDiffs = new WeakMap<FileDiffMetadata, FileDiffMetadata>();
let nextDiffKey = 0;
function keyedDiff(diff: FileDiffMetadata): FileDiffMetadata {
  let keyed = keyedDiffs.get(diff);
  if (!keyed) {
    nextDiffKey += 1;
    keyed = { ...diff, cacheKey: `diff-view-${nextDiffKey}` };
    keyedDiffs.set(diff, keyed);
  }
  return keyed;
}

// The pool rejects a task it drops because it terminated or the task was
// replaced; neither is a failure.
const CANCELED_TASK = 'WorkerPoolManager: operation canceled';

async function primeHighlight(
  pool: WorkerPoolManager,
  diff: FileDiffMetadata,
  span: Span
) {
  try {
    await pool.primeDiffHighlightCache(diff);
    span.setAttr('diff.highlight_outcome', 'success');
  } catch (error) {
    const canceled =
      error instanceof Error && error.message.startsWith(CANCELED_TASK);
    span.setAttr('diff.highlight_outcome', canceled ? 'cancelled' : 'error');
    if (!canceled) span.error(error);
  } finally {
    span.end();
  }
}

export type PierreFileDiffHandle = {
  /** A line's offset below the diff's top edge, known before it renders. */
  lineTop: (lineNumber: number, side: LineRange['side']) => number | undefined;
};

export function PierreFileDiff(props: {
  path: string;
  diff: FileDiffMetadata;
  diffStyle: DiffStyle;
  themeType: ThemeType;
  /** Where host content hangs on this file. */
  annotations: LineAnnotation[];
  /** The content under one of `annotations`, by its key. */
  renderAnnotation: (key: string) => JSX.Element;
  /** The lines to light on this file, such as a range being annotated. */
  selection: LineRange | undefined;
  /** Turns on the gutter "+"; omit for a diff whose lines cannot be picked. */
  onSelectLines?: (range: LineRange) => void;
  /** CSS injected into Pierre's shadow root. */
  unsafeCSS?: string;
  hunkSeparators?: FileDiffOptions<string>['hunkSeparators'];
  /** Windows the diff's lines against this scroll owner; omit to render every line. */
  virtualizer?: Virtualizer;
  /** Where a line sits below the top of this diff, for lines not rendered yet. */
  ref?: (handle: PierreFileDiffHandle) => void;
  /** A ready pool to highlight in; read once, when the diff mounts. */
  workers?: WorkerPoolManager;
}) {
  const owner = getOwner();
  let container!: HTMLDivElement;
  let instance: FileDiff<string> | VirtualizedFileDiff<string> | undefined;
  // Pierre creates an annotation's element again when rows before it change,
  // on a layout switch, and when a windowed file returns from its placeholder.
  // Each key keeps one Solid root, so a reply being written survives those.
  const roots = new Map<
    string,
    { element: HTMLElement; dispose: () => void }
  >();
  const resizes =
    props.virtualizer && typeof ResizeObserver !== 'undefined'
      ? new ResizeObserver(() => {
          if (instance instanceof VirtualizedFileDiff)
            props.virtualizer?.requestHeightReconcile(instance);
        })
      : undefined;

  const disposeRoots = () => {
    for (const root of roots.values()) root.dispose();
    roots.clear();
  };

  const annotations = createMemo((): DiffLineAnnotation<string>[] =>
    props.annotations
      .map(({ key, side, lineNumber }) => ({ side, lineNumber, metadata: key }))
      .sort(
        (a, b) => a.lineNumber - b.lineNumber || a.side.localeCompare(b.side)
      )
  );

  const renderAnnotation = (annotation: DiffLineAnnotation<string>) => {
    const key = annotation.metadata;
    const existing = roots.get(key);
    if (existing) return existing.element;
    const element = document.createElement('div');
    roots.set(key, {
      element,
      dispose: render(() => props.renderAnnotation(key), element, undefined, {
        owner,
      }),
    });
    // A windowed diff estimates line heights; an annotation that grows later
    // (a reply composer, an image) asks Pierre to measure its row again.
    resizes?.observe(element);
    return element;
  };

  // Annotations that leave the list take their roots with them.
  createEffect(
    on(annotations, (list) => {
      const keys = new Set(list.map((annotation) => annotation.metadata));
      for (const [key, root] of roots) {
        if (keys.has(key)) continue;
        resizes?.unobserve(root.element);
        root.dispose();
        roots.delete(key);
      }
    })
  );

  // Starts the diff's highlight in the pool before it renders, so the render
  // joins that task instead of submitting its own; the task settles as the
  // tokens arrive and the diff repaints with them. A cached diff starts none,
  // nor does one Pierre always shows as plain text for its size.
  const highlightInWorker = (
    pool: WorkerPoolManager,
    diff: FileDiffMetadata,
    parent: Span
  ) => {
    if (pool.getDiffResultCache(diff)) return;
    const lines = Math.max(
      diff.additionLines.length,
      diff.deletionLines.length
    );
    if (lines > DEFAULT_TOKENIZE_MAX_LENGTH) return;
    const span = parent.span('diff.highlight');
    span.setAttr('diff.rows', diff.unifiedLineCount);
    fireAndForget(primeHighlight(pool, diff, span), 'diff-view-highlight');
  };

  // A unified drag can run from deleted lines into added ones; its ends are
  // then in different numberings, so they are kept as given, not reordered.
  const onGutterUtilityClick = (range: SelectedLineRange) => {
    const side = range.endSide ?? range.side ?? 'additions';
    const startSide = range.side ?? side;
    props.onSelectLines?.(
      startSide === side
        ? {
            path: props.path,
            side,
            lineNumber: Math.min(range.start, range.end),
            endLineNumber: Math.max(range.start, range.end),
          }
        : {
            path: props.path,
            side,
            startSide,
            lineNumber: range.start,
            endLineNumber: range.end,
          }
    );
  };

  const currentOptions = (): FileDiffOptions<string> => ({
    ...BASE_OPTIONS,
    hunkSeparators: props.hunkSeparators ?? BASE_OPTIONS.hunkSeparators,
    diffStyle: props.diffStyle,
    themeType: props.themeType,
    unsafeCSS: `${LIT_LINE_CSS}${props.onSelectLines ? GUTTER_UTILITY_CSS : ''}${props.unsafeCSS ?? ''}`,
    renderAnnotation,
    enableGutterUtility: props.onSelectLines !== undefined,
    onGutterUtilityClick: props.onSelectLines
      ? onGutterUtilityClick
      : undefined,
  });

  // A windowed diff needs its container in the document before the first
  // render, so the virtualizer can observe where it sits. A plain diff lets
  // Pierre create its container inside the wrapper.
  let fileContainer: HTMLElement | undefined;
  const workers = props.workers;

  onMount(() => {
    if (props.virtualizer) {
      fileContainer = document.createElement(DIFFS_TAG_NAME);
      container.append(fileContainer);
    }
    instance = props.virtualizer
      ? new VirtualizedFileDiff<string>(
          currentOptions(),
          props.virtualizer,
          undefined,
          workers
        )
      : new FileDiff<string>(currentOptions(), workers);
    props.ref?.({
      lineTop: (lineNumber, side) =>
        instance instanceof VirtualizedFileDiff
          ? instance.getLinePosition(lineNumber, side)?.top
          : undefined,
    });
  });

  // A new diff or layout re-renders from scratch; a change to the
  // annotations re-renders too, since Pierre only stores annotations handed
  // to `setLineAnnotations` and paints them on the next render. Elements for
  // unchanged annotations are kept across renders. A layout change must be
  // forced: Pierre otherwise treats unchanged content as a partial render.
  createEffect(
    on(
      [() => props.diff, () => props.diffStyle, annotations],
      ([diff, diffStyle, list], previous) => {
        if (!instance) return;
        instance.setOptions(currentOptions());
        const fileDiff = workers ? keyedDiff(diff) : diff;
        // A windowed diff highlights its whole file on the main thread as it
        // first renders, the costliest step of a long file; time it. With a
        // pool that step moves to a worker, timed by `diff.highlight`.
        const span =
          fileContainer || workers
            ? Telemetry.span('diff.render', { sampling: 'perf' })
            : undefined;
        span?.setAttr('diff.rows', diff.unifiedLineCount);
        span?.setAttr('diff.style', diffStyle);
        span?.setAttr('diff.worker', workers !== undefined);
        try {
          if (workers && span) highlightInWorker(workers, fileDiff, span);
          instance.render({
            fileDiff,
            ...(fileContainer
              ? { fileContainer }
              : { containerWrapper: container }),
            lineAnnotations: list,
            forceRender: previous !== undefined && previous[1] !== diffStyle,
          });
        } finally {
          span?.end();
        }
      }
    )
  );

  // Pierre lights one range per file. It follows the host: the range being
  // annotated, one the host points at (a focused comment or code link), or
  // none. Not deferred: a range pointed at before this body mounted (a
  // collapsed or off-screen file) lights on the first render.
  createEffect(
    on(
      () => props.selection,
      (selection) => {
        instance?.setSelectedLines(
          selection
            ? {
                start: selection.lineNumber,
                side: selection.startSide ?? selection.side,
                end: selection.endLineNumber,
                endSide: selection.side,
              }
            : null,
          { notify: false }
        );
      }
    )
  );

  createEffect(
    on(
      () => props.themeType,
      (themeType) => instance?.setThemeType(themeType),
      { defer: true }
    )
  );

  onCleanup(() => {
    resizes?.disconnect();
    disposeRoots();
    instance?.cleanUp();
    instance = undefined;
  });

  return (
    <div
      ref={container}
      class="overflow-hidden bg-surface"
      style={DIFF_STYLE}
    />
  );
}
