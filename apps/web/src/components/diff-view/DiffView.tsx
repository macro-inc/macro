/**
 * A stack of file diffs from one patch. `Root` pairs the host's files with
 * the patch and holds the view's state; a list renderer (`Stack`) draws the
 * files, and the host composes each file's header and whatever hangs under
 * its lines. Toolbar parts (`CollapseAll`, `StyleToggle`) go wherever the
 * host puts them inside `Root`.
 */

import { createRenderQueue } from '@app/lib/utils/create-render-queue';
import {
  startUiOperation,
  type UiOperation,
} from '@app/observability/ui-operation';
import ArrowsInIcon from '@icon/system/regular/arrows-in.svg';
import ArrowsOutIcon from '@icon/system/regular/arrows-out.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import {
  DIFFS_TAG_NAME,
  type FileDiffMetadata,
  type FileDiffOptions,
  Virtualizer,
} from '@pierre/diffs';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { debounce } from '@solid-primitives/scheduled';
import { Button, Card, cn, Tabs } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
  useContext,
} from 'solid-js';
import type { CardProps } from '../ui/components/Card';
import { createDiffCollapse, type DiffCollapse } from './collapse';
import { createDiffReveal } from './create-diff-reveal';
import { DiffCounts } from './DiffCounts';
import { type DiffFile, type DiffStyle, splitPath } from './model/diff-file';
import type { LineAnnotation, LineRange } from './model/lines';
import { type DiffEntry, matchFilesToDiffs, parsePatch } from './model/patch';
import { useDiffViewWorkers } from './pierre/diff-workers';
import {
  needsLineWindowing,
  PierreFileDiff,
  type PierreFileDiffHandle,
} from './pierre/PierreFileDiff';
import { createThemeType, type ThemeType } from './pierre/theme';
import { StatusLetter } from './StatusLetter';

type DiffViewContextValue = {
  entries: Accessor<DiffEntry[]>;
  ready: Accessor<boolean>;
  diffStyle: Accessor<DiffStyle>;
  themeType: Accessor<ThemeType>;
  collapse: DiffCollapse;
  active: Accessor<string | undefined>;
};

const DiffViewContext = createContext<DiffViewContextValue>();
const FileContext = createContext<DiffEntry>();

function useDiffView(): DiffViewContextValue {
  const context = useContext(DiffViewContext);
  if (!context) throw new Error('DiffView parts must be inside DiffView.Root');
  return context;
}

function useDiffFile(): DiffEntry {
  const entry = useContext(FileContext);
  if (!entry) throw new Error('DiffView file parts must be inside a file');
  return entry;
}

function Root(
  props: ParentProps<{
    files: readonly DiffFile[];
    /** The unified patch behind `files`; empty when no file has diff text. */
    patch: string;
    diffStyle: DiffStyle;
    /** Defaults to collapse state kept in memory. */
    collapse?: DiffCollapse;
    /** The file to bring into view; each change scrolls to it again. */
    active?: string;
  }>
) {
  const queue = createRenderQueue();
  // Hosts can invalidate their patch accessor without changing its text (for
  // example, spotlighting the pane). Do not reparse or remount those diffs.
  const patch = createMemo(() => props.patch);
  const [parsed, setParsed] = createSignal<{
    patch: string;
    diffs: ReturnType<typeof parsePatch>;
  }>();
  // Parsing a cached patch must not block the click that opens the pane.
  createEffect(
    on(patch, (patch) => {
      queue.enqueue('patch', () =>
        setParsed({ patch, diffs: parsePatch(patch) })
      );
    })
  );
  const entries = createMemo(() => {
    const current = parsed();
    return current?.patch === patch()
      ? matchFilesToDiffs(props.files, current.diffs)
      : [];
  });
  const view: DiffViewContextValue = {
    entries,
    ready: () => parsed()?.patch === patch(),
    diffStyle: () => props.diffStyle,
    themeType: createThemeType(),
    collapse: props.collapse ?? createDiffCollapse(() => props.files),
    active: () => props.active,
  };
  return (
    <DiffViewContext.Provider value={view}>
      {props.children}
    </DiffViewContext.Provider>
  );
}

/** What a list renderer asks of the host for each file. */
type DiffListProps = {
  /** What a file's sticky header shows; defaults to its caret, path, and counts. */
  header?: (entry: DiffEntry) => JSX.Element;
  /** Where host content hangs on a file. */
  annotations?: (entry: DiffEntry) => LineAnnotation[];
  /** The content under one of a file's annotations. */
  renderAnnotation?: (entry: DiffEntry, key: string) => JSX.Element;
  /**
   * The lines to light, one range at a time: the range being annotated, or one
   * the host points at, such as a focused comment's.
   */
  selection?: Accessor<LineRange | undefined>;
  /**
   * Lines to scroll to once the active file has scrolled in, such as a code
   * link's. They should also be in `selection`, since the lit line is the
   * one scrolled to.
   */
  reveal?: Accessor<LineRange | undefined>;
  /** Turns on the gutter "+" for picking lines; omit for a read-only diff. */
  onSelectLines?: (range: LineRange) => void;
  /**
   * CSS injected into Pierre's shadow root, e.g. to restyle annotation rows.
   * It targets Pierre's internal markup, so it can break on an upgrade.
   */
  unsafeCSS?: string;
  /** Optional host-specific hunk labels; defaults retain the shared viewer's rendering. */
  hunkSeparators?: FileDiffOptions<string>['hunkSeparators'];
  /** Host content below a file's diff, without inventing missing line anchors. */
  footer?: (entry: DiffEntry) => JSX.Element;
  /** Optional host rendering for absent diff text; undefined keeps the default note. */
  renderNote?: (entry: DiffEntry) => JSX.Element;
  contentClass?: string;
  headerClass?: string;
  /** Optional file-card surface; the stack around cards remains host-owned. */
  fileClass?: string;
  /** Raise file cards relative to the host; omitted inherits the current Layer. */
  fileOffset?: number;
  /** Use the Card's own surface variant; omitted retains the outlined default. */
  fileVariant?: CardProps['variant'];
  /** Toggle a file from non-interactive header space; defaults keep disclosure-only behavior. */
  collapseOnHeaderClick?: boolean;
  class?: string;
  /** Use the host page for vertical scrolling; omitted keeps the standalone stack scroller. */
  scrollElement?: HTMLElement;
  /** Sticky file-header offset inside the scroll owner, including host toolbars. */
  stickyOffset?: string;
};

const FLASH_MS = 900;
/** Stacks with more files than this release bodies far from the viewport. */
const RELEASE_FILE_COUNT = 50;
/** Tries to find a windowed line's row after scrolling to its estimate. */
const LINE_RETRIES = 10;

function DefaultHeader() {
  return (
    <>
      <CollapseButton />
      <FilePath />
      <FileCounts />
    </>
  );
}

/** Plain note shown in place of a diff body. */
function DiffNote(props: { children: JSX.Element }) {
  return (
    <div class="px-3 py-2.5 text-xs text-ink-subtle">{props.children}</div>
  );
}

/** A file body that has not rendered yet. */
function BodySkeleton(props: { path: string }) {
  return (
    <Skeleton.Root
      label={`Loading diff for ${props.path}`}
      class="h-40 px-4 py-3"
    >
      <Skeleton.Text
        lines={6}
        size="xs"
        widths={['3/4', '1/2', '2/3', '4/5', '2/5', '3/5']}
      />
    </Skeleton.Root>
  );
}

/** Every file as its own card, each rendered by its own Pierre instance. */
function Stack(props: DiffListProps) {
  const view = useDiffView();
  const activePath = createMemo(view.active);
  const [flashing, setFlashing] = createSignal<string>();
  let stack!: HTMLDivElement;
  const scroller = () => props.scrollElement ?? stack;
  const diffReveal = createDiffReveal(scroller, {
    keep: (path) => path === anchoredPath || path === pendingSelection,
    release: () => view.entries().length > RELEASE_FILE_COUNT,
  });
  // Pierre windows a long diff's lines against the scroll owner: it renders
  // the rows near the viewport and estimates, then measures, the rest. Only
  // long diffs connect, since every connected file is re-measured whenever
  // the page resizes. Webviews without IntersectionObserver render every line.
  const virtualizer =
    typeof IntersectionObserver === 'undefined' ? undefined : new Virtualizer();
  let column!: HTMLDivElement;
  onMount(() => virtualizer?.setup(scroller(), column));
  onCleanup(() => virtualizer?.cleanUp());
  // A long diff takes seconds to highlight, so a worker does it: the stack
  // holds the shared pool while it has one, and a long body waits for the
  // pool to start, then highlights in it, or on the main thread if it failed.
  // Once held, the pool stays for the stack's life: a new patch empties the
  // entries until it is parsed, which must not restart the workers.
  const hasLongDiff = createMemo<boolean>(
    (held) =>
      held ||
      view
        .entries()
        .some(
          (entry) => entry.diff !== undefined && needsLineWindowing(entry.diff)
        ),
    false
  );
  const diffWorkers = createMemo(() =>
    hasLongDiff() ? useDiffViewWorkers() : undefined
  );
  const workersStarting = () => diffWorkers()?.().kind === 'loading';
  const workerPool = () => {
    const state = diffWorkers()?.();
    return state?.kind === 'ready' ? state.pool : undefined;
  };
  const diffWaitsForWorkers = (diff: FileDiffMetadata) =>
    workersStarting() && needsLineWindowing(diff);
  const waitsForWorkers = (path: string) => {
    if (!workersStarting()) return false;
    const diff = view.entries().find((entry) => entry.file.path === path)?.diff;
    return diff !== undefined && diffWaitsForWorkers(diff);
  };
  const diffHandles = new Map<string, PierreFileDiffHandle>();
  let anchoredPath: string | undefined;
  let pendingSelection = activePath();
  let scrollingToAnchor = false;
  let resizePending = false;
  // The line a code link revealed, held centred while files above it still
  // render, until the user takes over scrolling.
  let revealed: Element | undefined;
  // A line Pierre has not rendered yet, scrolled to from its estimated offset.
  let linePending: LineRange | undefined;
  let lineRetries = 0;
  // A jump to a file, or to a line in it, is timed until the target has
  // rendered in place: a released or queued body mounts first, and a line in
  // a windowed diff renders only after the scroll to its estimated offset.
  let jump: UiOperation | undefined;
  const endJump = (outcome?: 'cancelled') => {
    if (outcome) jump?.finish(outcome);
    else jump?.afterPaint();
    jump = undefined;
  };
  // A file jump ends once its body shows; a line jump ends in revealLine.
  const checkJump = () => {
    if (!jump || !anchoredPath || !diffReveal.visible(anchoredPath)) return;
    if (props.reveal?.()?.path === anchoredPath) return;
    // A long body's skeleton is not the file yet; its render resizes the card.
    if (waitsForWorkers(anchoredPath)) return;
    endJump();
  };
  onCleanup(() => endJump('cancelled'));
  const keepRevealed = () => {
    if (!revealed?.isConnected) return;
    const box = revealed.getBoundingClientRect();
    const view = scroller().getBoundingClientRect();
    const drift = box.top + box.height / 2 - (view.top + view.height / 2);
    if (Math.abs(drift) > 1) {
      revealed.scrollIntoView({ block: 'center', behavior: 'instant' });
    }
  };
  const alignAnchor = () => {
    if (linePending) return;
    const card = anchoredPath ? diffReveal.card(anchoredPath) : undefined;
    if (!card?.isConnected) return;
    const margin =
      Number.parseFloat(getComputedStyle(card).scrollMarginTop) || 0;
    const offset =
      card.getBoundingClientRect().top -
      scroller().getBoundingClientRect().top -
      scroller().clientTop -
      margin;
    if (Math.abs(offset) > 1) {
      card.scrollIntoView({ block: 'start', behavior: 'instant' });
    }
  };
  // Once the anchored file has settled, a line to reveal takes over: scroll
  // it in and stop holding the file header. Pierre draws lines in its shadow
  // root, numbered per side; until the body has rendered there is no line
  // yet, and a later resize tries again. A line outside the diff's hunks has
  // no row, and the file header stays.
  const revealLine = () => {
    const range = props.reveal?.();
    if (!anchoredPath || range?.path !== anchoredPath) return;
    const diffElement = diffReveal
      .card(anchoredPath)
      ?.querySelector(DIFFS_TAG_NAME);
    const root = diffElement?.shadowRoot;
    // Split view numbers each column's rows by its own side; unified view
    // has one column, where the other side's changed rows share numbers.
    const otherSide =
      range.side === 'deletions' ? 'change-addition' : 'change-deletion';
    const row = `[data-line="${range.lineNumber}"]:not([data-line-type="${otherSide}"])`;
    const line =
      root?.querySelector(`[data-${range.side}] ${row}`) ??
      root?.querySelector(row);
    if (!line) {
      // A line outside the diff's hunks has no row: the file is the target.
      // A body waiting for the worker pool has no diff yet; it renders
      // later and its resize looks again.
      if (
        !scrollToUnrenderedLine(range, diffElement) &&
        diffReveal.visible(anchoredPath) &&
        !waitsForWorkers(anchoredPath)
      )
        endJump();
      return;
    }
    endJump();
    releaseAnchor();
    revealed = line;
    line.scrollIntoView({ block: 'center', behavior: 'smooth' });
  };
  // A windowed diff renders rows only near the viewport, so a line deep in a
  // long file has none yet. Jump to where Pierre places it; the row renders
  // there, and the next settle or resize finds it and centres it smoothly.
  // The estimate moves while the body first renders, so each try re-aims.
  const scrollToUnrenderedLine = (
    range: LineRange,
    diffElement: Element | null | undefined
  ): boolean => {
    if (!diffElement) return false;
    const top = diffHandles
      .get(range.path)
      ?.lineTop(range.lineNumber, range.side);
    if (top === undefined) return false;
    linePending = range;
    jump?.span.setAttr('diff.line_windowed', true);
    const element = scroller();
    const wanted =
      element.scrollTop +
      diffElement.getBoundingClientRect().top -
      element.getBoundingClientRect().top +
      top -
      element.clientHeight / 2;
    const target = Math.min(
      Math.max(0, wanted),
      element.scrollHeight - element.clientHeight
    );
    // Already there, but the row has not rendered yet: look again shortly.
    if (Math.abs(target - element.scrollTop) < 2) {
      if (lineRetries < LINE_RETRIES) {
        lineRetries += 1;
        settleAnchor();
      } else endJump();
      return true;
    }
    scrollingToAnchor = true;
    element.scrollTo({ top: target, behavior: 'instant' });
    settleAnchor();
    return true;
  };
  // Wait for a quiet scroll interval so resize corrections do not interrupt
  // the initial smooth jump. Scroll events extend the interval on every frame.
  const settleAnchor = debounce(() => {
    scrollingToAnchor = false;
    if (resizePending) {
      resizePending = false;
      alignAnchor();
    }
    revealLine();
    checkJump();
  }, 120);
  const releaseAnchor = () => {
    endJump('cancelled');
    // The held body may now be far away; let the reveal decide again.
    const held = anchoredPath;
    revealed = undefined;
    linePending = undefined;
    lineRetries = 0;
    anchoredPath = undefined;
    if (held) diffReveal.recheck(held);
    pendingSelection = undefined;
    scrollingToAnchor = false;
    resizePending = false;
    settleAnchor.clear();
  };
  onCleanup(() => settleAnchor.clear());
  const clearFlash = debounce(() => setFlashing(undefined), FLASH_MS);
  onCleanup(() => clearFlash.clear());

  // Queued bodies and Pierre's later highlighting can resize cards above the
  // selected file. Keep its header aligned until the user takes over scrolling.
  if (typeof ResizeObserver !== 'undefined') {
    createResizeObserver(
      () => {
        view.entries();
        return diffReveal.cards();
      },
      () => {
        if (scrollingToAnchor) {
          resizePending = true;
          return;
        }
        alignAnchor();
        revealLine();
        keepRevealed();
        checkJump();
      }
    );
  }

  // Jumping to a file is a DOM concern: scroll the card in and flash it.
  createEffect(
    on(
      [activePath, view.entries],
      ([path], previous) => {
        if (path !== previous?.[0]) {
          releaseAnchor();
          clearFlash.clear();
          setFlashing(undefined);
          pendingSelection = path;
        }
        // Entry refreshes must not reselect an unchanged path after the user
        // takes over scrolling. A pending selection still waits for its card.
        if (!path || pendingSelection !== path) return;
        diffReveal.reveal(path);
        const card = diffReveal.card(path);
        if (!card) return;
        pendingSelection = undefined;
        anchoredPath = path;
        jump = startUiOperation('diff.jump', {
          attributes: {
            'diff.file_count': view.entries().length,
            'diff.body_mounted': diffReveal.visible(path),
            'diff.body_released':
              !diffReveal.visible(path) &&
              diffReveal.height(path) !== undefined,
            'diff.line': props.reveal?.()?.path === path,
          },
        });
        scrollingToAnchor = true;
        card.scrollIntoView({ block: 'start', behavior: 'smooth' });
        settleAnchor();
        setFlashing(path);
        clearFlash();
      },
      { defer: true }
    )
  );

  // Host scroll events do not bubble from the page to this descendant. Bind
  // anchoring and user-intent release to the actual vertical scroll owner.
  createEffect(() => {
    const element = scroller();
    const onScroll = () => {
      if (scrollingToAnchor) settleAnchor();
    };
    element.addEventListener('scroll', onScroll);
    element.addEventListener('wheel', releaseAnchor, { passive: true });
    element.addEventListener('pointerdown', releaseAnchor);
    element.addEventListener('keydown', releaseAnchor);
    onCleanup(() => {
      element.removeEventListener('scroll', onScroll);
      element.removeEventListener('wheel', releaseAnchor);
      element.removeEventListener('pointerdown', releaseAnchor);
      element.removeEventListener('keydown', releaseAnchor);
    });
  });

  // Padding lives on the inner column: on the scroller itself it insets the
  // sticky headers, leaving a band above them where lines scroll into view.
  return (
    <div
      ref={stack}
      class={cn(
        'min-w-0',
        !props.scrollElement &&
          'min-h-0 flex-1 overflow-y-auto scroll-smooth motion-reduce:scroll-auto',
        props.class
      )}
      aria-busy={!view.ready()}
    >
      <Show when={!view.ready()}>
        <Skeleton.Root label="Loading the diff" class="h-40 px-4 py-3">
          <Skeleton.Text
            lines={6}
            size="xs"
            widths={['3/4', '1/2', '2/3', '4/5', '2/5', '3/5']}
          />
        </Skeleton.Root>
      </Show>
      <div
        ref={column}
        class={cn('flex min-w-0 flex-col gap-3 p-3 pb-24', props.contentClass)}
      >
        <For each={view.entries()}>
          {(entry) => {
            const path = () => entry.file.path;
            const collapsed = () => view.collapse.isCollapsed(path());
            const selection = () => {
              const range = props.selection?.();
              return range?.path === path() ? range : undefined;
            };
            return (
              <FileContext.Provider value={entry}>
                <Card
                  offset={props.fileOffset}
                  variant={props.fileVariant}
                  ref={(element: HTMLDivElement) =>
                    diffReveal.register(path(), element)
                  }
                  style={
                    props.stickyOffset
                      ? {
                          'scroll-margin-top': `calc(${props.stickyOffset} + 0.75rem)`,
                        }
                      : undefined
                  }
                  class={cn(
                    'shrink-0 scroll-mt-3 overflow-clip transition',
                    flashing() === path() &&
                      'border-accent ring-2 ring-selected',
                    props.fileClass
                  )}
                  data-path={path()}
                >
                  <header
                    onClick={(event) => {
                      if (
                        !props.collapseOnHeaderClick ||
                        event.defaultPrevented
                      )
                        return;
                      // Outer focus and group wrappers are not header actions.
                      const target = event.target;
                      const interactive =
                        target instanceof Element
                          ? target.closest(
                              'a, button, input, select, textarea, label, [role="button"], [role="checkbox"], [role="switch"], [role="group"], [contenteditable="true"], [tabindex]'
                            )
                          : null;
                      if (
                        interactive &&
                        interactive !== event.currentTarget &&
                        event.currentTarget.contains(interactive)
                      )
                        return;
                      view.collapse.toggle(path());
                    }}
                    style={
                      props.stickyOffset
                        ? { top: props.stickyOffset }
                        : undefined
                    }
                    class={cn(
                      'sticky top-0 z-5 flex h-10 items-center gap-1 bg-surface px-1.5 transition-colors duration-150 hover:overlay-hover motion-reduce:transition-none',
                      !collapsed() && 'border-b border-edge-muted',
                      props.headerClass
                    )}
                  >
                    {props.header ? props.header(entry) : <DefaultHeader />}
                  </header>
                  <Show when={!collapsed()}>
                    <Show
                      when={diffReveal.visible(path())}
                      fallback={
                        <Show
                          when={diffReveal.height(path())}
                          fallback={<BodySkeleton path={path()} />}
                        >
                          {/* A released body keeps its measured height; as it
                              comes back into view it shows a skeleton there. */}
                          {(height) => (
                            <div style={{ height: `${height()}px` }}>
                              <Show when={diffReveal.near(path())}>
                                <Skeleton.Root
                                  label={`Loading diff for ${path()}`}
                                  class="h-full overflow-hidden px-4 py-3"
                                >
                                  <Skeleton.Text
                                    lines={6}
                                    size="xs"
                                    widths={[
                                      '3/4',
                                      '1/2',
                                      '2/3',
                                      '4/5',
                                      '2/5',
                                      '3/5',
                                    ]}
                                  />
                                </Skeleton.Root>
                              </Show>
                            </div>
                          )}
                        </Show>
                      }
                    >
                      <div
                        ref={(element) =>
                          diffReveal.registerBody(path(), element)
                        }
                        onPointerDown={() => diffReveal.pin(path())}
                        onFocusIn={() => diffReveal.pin(path())}
                      >
                        <Show
                          when={!entry.note}
                          fallback={
                            props.renderNote?.(entry) ?? (
                              <DiffNote>{entry.note}</DiffNote>
                            )
                          }
                        >
                          <Show when={entry.diff}>
                            {(diff) => (
                              <Show
                                when={!diffWaitsForWorkers(diff())}
                                fallback={<BodySkeleton path={path()} />}
                              >
                                <PierreFileDiff
                                  path={path()}
                                  diff={diff()}
                                  diffStyle={view.diffStyle()}
                                  themeType={view.themeType()}
                                  annotations={props.annotations?.(entry) ?? []}
                                  renderAnnotation={(key) =>
                                    props.renderAnnotation?.(entry, key)
                                  }
                                  selection={selection()}
                                  onSelectLines={props.onSelectLines}
                                  unsafeCSS={props.unsafeCSS}
                                  hunkSeparators={props.hunkSeparators}
                                  virtualizer={
                                    needsLineWindowing(diff())
                                      ? virtualizer
                                      : undefined
                                  }
                                  workers={
                                    needsLineWindowing(diff())
                                      ? workerPool()
                                      : undefined
                                  }
                                  ref={(handle) => {
                                    const key = path();
                                    diffHandles.set(key, handle);
                                    onCleanup(() => {
                                      if (diffHandles.get(key) === handle)
                                        diffHandles.delete(key);
                                    });
                                  }}
                                />
                              </Show>
                            )}
                          </Show>
                        </Show>
                      </div>
                    </Show>
                    {props.footer?.(entry)}
                  </Show>
                </Card>
              </FileContext.Provider>
            );
          }}
        </For>
      </div>
    </div>
  );
}

/** Shows or hides the file's diff. */
function CollapseButton() {
  const { collapse } = useDiffView();
  const entry = useDiffFile();
  const collapsed = () => collapse.isCollapsed(entry.file.path);
  const base = () => splitPath(entry.file.path).base;
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-expanded={!collapsed()}
      aria-label={`${collapsed() ? 'Show' : 'Hide'} ${base()}`}
      tooltip={collapsed() ? 'Show this diff' : 'Hide this diff'}
      onClick={() => collapse.toggle(entry.file.path)}
    >
      <CaretRightIcon
        class={cn(
          'size-3.5 shrink-0 transition-transform duration-100 motion-reduce:transition-none',
          !collapsed() && 'rotate-90'
        )}
      />
    </Button>
  );
}

/** The file's status and path, where a rename shows where it came from. */
function FilePath() {
  const { collapse } = useDiffView();
  const entry = useDiffFile();
  const file = () => entry.file;
  const path = () => splitPath(file().path);
  return (
    <button
      type="button"
      class="flex h-7 min-w-0 flex-1 items-center gap-2 rounded-md px-1 text-left outline-none focus-visible:outline-2 focus-visible:outline-accent"
      aria-expanded={!collapse.isCollapsed(file().path)}
      title={file().path}
      onClick={() => collapse.toggle(file().path)}
    >
      <StatusLetter kind={file().kind} />
      <span class="flex min-w-0 items-baseline text-xs">
        <Show when={file().previousPath}>
          {(previous) => (
            <span class="truncate text-ink-subtle">
              {previous()}
              <span class="px-1">→</span>
            </span>
          )}
        </Show>
        <span class="min-w-0 shrink truncate text-ink-subtle">
          {path().dir}
        </span>
        <span class="max-w-full shrink-0 truncate font-medium text-ink">
          {path().base}
        </span>
      </span>
    </button>
  );
}

/** The file's added and deleted line totals. */
function FileCounts() {
  const entry = useDiffFile();
  return (
    <span class="flex shrink-0 items-center px-1 text-xs">
      <DiffCounts
        additions={entry.file.additions}
        deletions={entry.file.deletions}
      />
    </span>
  );
}

/** Collapses every diff to its header, or opens them all again. */
function CollapseAll(props: { iconOnly?: boolean }) {
  const { collapse } = useDiffView();
  return (
    <Button
      aria-label={collapse.anyExpanded() ? 'Collapse all' : 'Expand all'}
      variant="ghost"
      size={props.iconOnly ? 'icon-sm' : 'sm'}
      tooltip={
        collapse.anyExpanded()
          ? 'Hide every diff, keeping just the file headers'
          : 'Show every diff again'
      }
      onClick={() => collapse.toggleAll()}
    >
      {collapse.anyExpanded() ? (
        <ArrowsInIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
      ) : (
        <ArrowsOutIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
      )}
      <Show when={!props.iconOnly}>
        <span>{collapse.anyExpanded() ? 'Collapse all' : 'Expand all'}</span>
      </Show>
    </Button>
  );
}

/** Unified or side-by-side diffs. */
function StyleToggle(props: {
  value: DiffStyle;
  onChange: (style: DiffStyle) => void;
  class?: string;
  splitDisabled?: boolean;
}) {
  return (
    <Tabs
      touch="segmented"
      size="sm"
      aria-label="Diff layout"
      value={props.value}
      options={[
        { value: 'unified', label: 'Unified' },
        { value: 'split', label: 'Split', disabled: props.splitDisabled },
      ]}
      onChange={props.onChange}
      class={props.class}
    />
  );
}

export const DiffView = {
  Root,
  Stack,
  CollapseButton,
  FilePath,
  FileCounts,
  CollapseAll,
  StyleToggle,
};
