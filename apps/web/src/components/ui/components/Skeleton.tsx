import { t } from '@app/lib/i18n';
import {
  createContext,
  For,
  type JSX,
  onCleanup,
  type ParentProps,
  Show,
  useContext,
} from 'solid-js';
import { cn } from '../utils/classname';

/*
 * Content loading placeholders. `Root` is the one live region; atoms are
 * decorative and take their geometry from the type scale and the design
 * system's radii, so a skeleton and its loaded content have the same height.
 * Presets compose atoms and open their own Root unless one is already open.
 */

const InsideRoot = createContext(false);

function assertInsideRoot(atom: string) {
  if (import.meta.env.DEV && !useContext(InsideRoot)) {
    console.error(
      `Skeleton.${atom} renders outside a Skeleton.Root: wrap it in one, or pass a label to the preset.`
    );
  }
}

export type SkeletonRootProps = ParentProps<{
  /** What is loading, read by assistive technology ("Loading emails"). */
  label: string;
  /** Milliseconds before the skeleton shows; `0` for route frames. */
  delay?: number;
  class?: string;
}>;

/** `--skeleton-delay` in `index.css`. */
const DEFAULT_DELAY_MS = 150;
/** How long after a shown skeleton unmounts the next one still takes over. */
const HANDOFF_MS = 100;

/*
 * Skeletons that replace each other (a Suspense fallback, then a Show
 * fallback) must not blink: a Root that mounts while another shown Root is
 * mounted, or just after one unmounts, appears at once with no fade.
 */
let shownRoots = 0;
let lastShownUnmountAt = Number.NEGATIVE_INFINITY;

function takesOver() {
  const sinceUnmount = Date.now() - lastShownUnmountAt;
  return shownRoots > 0 || (sinceUnmount >= 0 && sinceUnmount < HANDOFF_MS);
}

/** Counts this Root as shown once its delay passes, until it unmounts. */
function trackShown(delay: number) {
  let shown = false;
  const markShown = () => {
    shown = true;
    shownRoots += 1;
  };
  const timeout = delay > 0 ? window.setTimeout(markShown, delay) : undefined;
  if (timeout === undefined) markShown();
  onCleanup(() => {
    window.clearTimeout(timeout);
    if (!shown) return;
    shownRoots -= 1;
    lastShownUnmountAt = Date.now();
  });
}

function LiveRegion(props: SkeletonRootProps) {
  const instant = takesOver();
  trackShown(instant ? 0 : (props.delay ?? DEFAULT_DELAY_MS));
  return (
    <span
      role="status"
      aria-busy="true"
      aria-label={props.label}
      data-reveal={instant ? 'instant' : 'delayed'}
      class={cn(!instant && 'skeleton-reveal', 'block', props.class)}
      style={
        props.delay === undefined || instant
          ? undefined
          : { '--skeleton-delay': `${props.delay}ms` }
      }
    >
      <span class="sr-only">{props.label}</span>
      {props.children}
    </span>
  );
}

/**
 * The live region and reveal timing. Layout is reserved from the first frame;
 * the skeleton is invisible for `delay`, then fades in, unless it replaces a
 * skeleton that was already showing. A Root inside another Root is a plain
 * wrapper, so one region announces one load.
 */
function Root(props: SkeletonRootProps) {
  const nested = useContext(InsideRoot);
  return (
    <InsideRoot.Provider value={true}>
      <Show
        when={!nested}
        fallback={
          <span class={cn('block', props.class)}>{props.children}</span>
        }
      >
        <LiveRegion {...props} />
      </Show>
    </InsideRoot.Provider>
  );
}

export type SkeletonWidth =
  | '1/4'
  | '1/3'
  | '2/5'
  | '1/2'
  | '3/5'
  | '2/3'
  | '3/4'
  | '4/5'
  | 'full'
  /** Pixels. */
  | number;

const WIDTHS: Record<Exclude<SkeletonWidth, number>, string> = {
  '1/4': 'w-1/4',
  '1/3': 'w-1/3',
  '2/5': 'w-2/5',
  '1/2': 'w-1/2',
  '3/5': 'w-3/5',
  '2/3': 'w-2/3',
  '3/4': 'w-3/4',
  '4/5': 'w-4/5',
  full: 'w-full',
};

function widthClass(width: SkeletonWidth) {
  return typeof width === 'number' ? undefined : WIDTHS[width];
}

function widthStyle(width: SkeletonWidth): JSX.CSSProperties | undefined {
  return typeof width === 'number' ? { width: `${width}px` } : undefined;
}

export type SkeletonLineSize = 'xs' | 'sm' | 'base' | 'lg' | 'title';

const LINE_SIZES: Record<SkeletonLineSize, string> = {
  xs: 'text-xs',
  sm: 'text-sm',
  base: 'text-base',
  lg: 'text-lg',
  title: 'text-2xl',
};

export type SkeletonLineProps = {
  /** The type size of the text it stands in for; the box is one line tall. */
  size?: SkeletonLineSize;
  width?: SkeletonWidth;
  class?: string;
};

/** One line of text: a pill about half the line-height, centered in a full line box. */
function Line(props: SkeletonLineProps) {
  assertInsideRoot('Line');
  const width = () => props.width ?? 'full';
  return (
    <span
      aria-hidden="true"
      class={cn(
        'flex h-lh min-w-0 shrink-0 items-center',
        LINE_SIZES[props.size ?? 'sm'],
        widthClass(width()),
        props.class
      )}
      style={widthStyle(width())}
    >
      <span class="skeleton block h-[0.55lh] w-full rounded-full" />
    </span>
  );
}

export type SkeletonTextProps = {
  lines?: number;
  size?: SkeletonLineSize;
  /** Per-line widths; by default every line is full and the last is ragged. */
  widths?: readonly SkeletonWidth[];
  class?: string;
};

/** A paragraph: `lines` full lines with a ragged last line. */
function Text(props: SkeletonTextProps) {
  assertInsideRoot('Text');
  const widths = (): readonly SkeletonWidth[] => {
    if (props.widths) return props.widths;
    const count = props.lines ?? 3;
    return Array.from({ length: count }, (_, index) =>
      index === count - 1 && count > 1 ? '3/5' : 'full'
    );
  };
  return (
    <span aria-hidden="true" class={cn('flex flex-col', props.class)}>
      <For each={widths()}>
        {(width) => <Line size={props.size} width={width} />}
      </For>
    </span>
  );
}

export type SkeletonCircleSize = 4 | 5 | 6 | 8 | 10;

const CIRCLE_SIZES: Record<SkeletonCircleSize, string> = {
  4: 'size-4',
  5: 'size-5',
  6: 'size-6',
  8: 'size-8',
  10: 'size-10',
};

/** An avatar or round icon, at the `Avatar` sizes. */
function Circle(props: { size?: SkeletonCircleSize; class?: string }) {
  assertInsideRoot('Circle');
  return (
    <span
      aria-hidden="true"
      class={cn(
        'skeleton block shrink-0 rounded-full',
        CIRCLE_SIZES[props.size ?? 6],
        props.class
      )}
    />
  );
}

export type SkeletonRadius = 'sm' | 'md' | 'lg' | 'xl' | 'full';

const RADII: Record<SkeletonRadius, string> = {
  sm: 'rounded-sm',
  md: 'rounded-md',
  lg: 'rounded-lg',
  xl: 'rounded-xl',
  full: 'rounded-full',
};

export type SkeletonAspect = '16/9' | '4/3' | '1/1' | number;

const ASPECTS: Record<Exclude<SkeletonAspect, number>, string> = {
  '16/9': 'aspect-video',
  '4/3': 'aspect-[4/3]',
  '1/1': 'aspect-square',
};

export type SkeletonBoxProps = {
  radius?: SkeletonRadius;
  aspect?: SkeletonAspect;
  /** Size and placement. */
  class?: string;
};

/** A card, media, icon, or control block. */
function Box(props: SkeletonBoxProps) {
  assertInsideRoot('Box');
  return (
    <span
      aria-hidden="true"
      class={cn(
        'skeleton block shrink-0',
        RADII[props.radius ?? 'md'],
        typeof props.aspect === 'string' && ASPECTS[props.aspect],
        props.class
      )}
      style={
        typeof props.aspect === 'number'
          ? { 'aspect-ratio': props.aspect }
          : undefined
      }
    />
  );
}

/* Presets */

export type SkeletonPresetProps = {
  /** Required unless the preset renders inside a `Skeleton.Root`. */
  label?: string;
  delay?: number;
  class?: string;
};

/** A preset's Root: its own when standalone, a plain wrapper inside another. */
function PresetRoot(
  props: ParentProps<SkeletonPresetProps & { name: string }>
) {
  const inside = useContext(InsideRoot);
  if (import.meta.env.DEV && !inside && !props.label) {
    console.error(
      `Skeleton.${props.name} needs a label when it renders outside a Skeleton.Root.`
    );
  }
  return (
    <Root
      label={props.label ?? t('common.loading')}
      delay={props.delay}
      class={props.class}
    >
      {props.children}
    </Root>
  );
}

const ROW_WIDTHS: readonly SkeletonWidth[] = [
  '3/5',
  '4/5',
  '1/2',
  '2/3',
  '3/4',
  '1/2',
  '4/5',
  '3/5',
];

function rowWidth(index: number) {
  return ROW_WIDTHS[index % ROW_WIDTHS.length];
}

export type SkeletonRowVariant = 'nav' | 'entity';

export type SkeletonRowProps = SkeletonPresetProps & {
  /** `nav` is a sidebar row; `entity` is a list row with trailing meta. */
  variant?: SkeletonRowVariant;
  leading?: 'icon' | 'avatar' | 'none';
  lines?: 1 | 2;
  meta?: boolean;
  width?: SkeletonWidth;
};

const ROW_HEIGHTS: Record<SkeletonRowVariant, string> = {
  nav: 'h-(--sidebar-row-height) gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11',
  entity: 'min-h-10 gap-2 px-3 py-1.5 touch:min-h-12',
};

/** A list row at the real row height: leading icon or avatar, lines, meta. */
function Row(props: SkeletonRowProps) {
  const variant = () => props.variant ?? 'nav';
  const leading = () => props.leading ?? 'icon';
  return (
    <PresetRoot
      name="Row"
      label={props.label}
      delay={props.delay}
      class={cn(
        'flex min-w-0 items-center',
        ROW_HEIGHTS[variant()],
        props.class
      )}
    >
      <Show when={leading() === 'icon'}>
        <Box radius="sm" class="size-4" />
      </Show>
      <Show when={leading() === 'avatar'}>
        <Circle size={variant() === 'nav' ? 5 : 8} />
      </Show>
      <span class="flex min-w-0 flex-1 flex-col">
        <Line size="sm" width={props.width ?? '3/5'} />
        <Show when={props.lines === 2}>
          <Line size="xs" width="2/5" />
        </Show>
      </span>
      <Show when={props.meta ?? variant() === 'entity'}>
        <Line size="xs" width={40} />
      </Show>
    </PresetRoot>
  );
}

export type SkeletonListVariant =
  | 'nav'
  | 'entity'
  | 'message'
  | 'channel-message'
  | 'thread';

export type SkeletonListProps = SkeletonPresetProps & {
  count?: number;
  variant?: SkeletonListVariant;
};

const MESSAGE_WIDTHS: readonly SkeletonWidth[] = ['2/3', '2/5', '3/4', '1/2'];

function MessageRow(props: { index: number; channel: boolean }) {
  return (
    <span
      class={cn(
        'flex gap-2',
        props.channel
          ? 'pt-(--regular-message-padding-t) pr-2 pb-2 pl-(--message-padding-x)'
          : 'px-4 py-2'
      )}
    >
      <Circle
        size={8}
        class={props.channel ? 'size-(--user-icon-width)' : undefined}
      />
      <span class="flex min-w-0 flex-1 flex-col gap-1">
        <Line size="xs" width={props.index % 2 === 0 ? 96 : 72} />
        <Line width={MESSAGE_WIDTHS[props.index % MESSAGE_WIDTHS.length]} />
        <Show when={props.index % MESSAGE_WIDTHS.length === 2}>
          <Line width="1/3" />
        </Show>
      </span>
    </span>
  );
}

function ThreadRow(props: { index: number }) {
  return (
    <span class="flex flex-col px-4 py-2.5">
      <Line size="sm" width={rowWidth(props.index)} />
      <Text lines={2} size="xs" />
    </span>
  );
}

/** `count` rows, for a first load or a load-more tail. */
function List(props: SkeletonListProps) {
  const variant = () => props.variant ?? 'nav';
  const rows = () => Array.from({ length: props.count ?? 8 }, (_, i) => i);
  return (
    <PresetRoot
      name="List"
      label={props.label}
      delay={props.delay}
      class={cn('flex min-w-0 flex-col', props.class)}
    >
      <For each={rows()}>
        {(index) => (
          <Show
            when={variant() === 'nav' || variant() === 'entity'}
            fallback={
              <Show
                when={
                  variant() === 'message' || variant() === 'channel-message'
                }
                fallback={<ThreadRow index={index} />}
              >
                <MessageRow
                  index={index}
                  channel={variant() === 'channel-message'}
                />
              </Show>
            }
          >
            <Row
              variant={variant() === 'entity' ? 'entity' : 'nav'}
              width={rowWidth(index)}
            />
          </Show>
        )}
      </For>
    </PresetRoot>
  );
}

/** A pane: a header bar over a nav list. Shell and split-pane fallbacks. */
function Pane(props: SkeletonPresetProps & { count?: number }) {
  return (
    <PresetRoot
      name="Pane"
      label={props.label}
      delay={props.delay}
      class={cn(
        'flex size-full min-h-24 flex-col overflow-hidden',
        props.class
      )}
    >
      <span class="flex h-12 shrink-0 items-center px-4">
        <Line size="sm" width={96} />
      </span>
      <List
        count={props.count ?? 6}
        class="gap-(--sidebar-row-gap) px-(--sidebar-gutter)"
      />
    </PresetRoot>
  );
}

export type SkeletonTableProps = SkeletonPresetProps & {
  rows?: number;
  columns?: number;
  /** `sheet` adds row numbers and lettered column headers. */
  variant?: 'table' | 'sheet';
  toolbar?: boolean;
};

const CELL_WIDTHS: readonly SkeletonWidth[] = [
  '3/4',
  '1/2',
  '2/3',
  '2/5',
  '3/5',
];

/** A toolbar, a header row, and a grid of cells. */
function Table(props: SkeletonTableProps) {
  const sheet = () => props.variant === 'sheet';
  const rows = () => Array.from({ length: props.rows ?? 8 }, (_, i) => i);
  const columns = () =>
    Array.from({ length: props.columns ?? (sheet() ? 8 : 5) }, (_, i) => i);
  const template = () =>
    sheet()
      ? `46px repeat(${columns().length}, 100px)`
      : `repeat(${columns().length}, minmax(0, 1fr))`;
  return (
    <PresetRoot
      name="Table"
      label={props.label}
      delay={props.delay}
      class={cn('flex min-h-0 min-w-0 flex-col overflow-hidden', props.class)}
    >
      <Show when={props.toolbar ?? !sheet()}>
        <span class="flex h-10 shrink-0 items-center gap-2 px-3">
          <Box radius="full" class="h-7 w-24" />
          <Box radius="full" class="h-7 w-16" />
        </span>
      </Show>
      <span
        class="grid shrink-0 border-b border-edge-muted"
        classList={{ 'h-8': !sheet(), 'h-6': sheet() }}
        style={{ 'grid-template-columns': template() }}
      >
        <Show when={sheet()}>
          <span class="border-r border-edge-muted" />
        </Show>
        <For each={columns()}>
          {() => (
            <span
              class="flex items-center px-3"
              classList={{ 'border-r border-edge-muted': sheet() }}
            >
              <Line size="xs" width={sheet() ? '1/4' : '1/2'} />
            </span>
          )}
        </For>
      </span>
      <For each={rows()}>
        {(row) => (
          <span
            class="grid shrink-0 border-b border-edge-muted"
            classList={{ 'h-9': !sheet(), 'h-[21px]': sheet() }}
            style={{ 'grid-template-columns': template() }}
          >
            <Show when={sheet()}>
              <span class="flex items-center justify-center border-r border-edge-muted">
                <Line size="xs" width={12} />
              </span>
            </Show>
            <For each={columns()}>
              {(column) => (
                <span
                  class="flex items-center px-3"
                  classList={{ 'border-r border-edge-muted px-1.5': sheet() }}
                >
                  <Line
                    size={sheet() ? 'xs' : 'sm'}
                    width={CELL_WIDTHS[(row * 3 + column) % CELL_WIDTHS.length]}
                  />
                </span>
              )}
            </For>
          </span>
        )}
      </For>
    </PresetRoot>
  );
}

/** Lanes of cards. */
function Board(
  props: SkeletonPresetProps & { lanes?: number; cards?: number }
) {
  const lanes = () => Array.from({ length: props.lanes ?? 3 }, (_, i) => i);
  const cards = (lane: number) =>
    Array.from({ length: Math.max(1, (props.cards ?? 3) - (lane % 2)) });
  return (
    <PresetRoot
      name="Board"
      label={props.label}
      delay={props.delay}
      class={cn('flex min-h-0 gap-4 overflow-hidden px-4', props.class)}
    >
      {/* The kanban lane frame: 21rem wide, its header, then cards. */}
      <For each={lanes()}>
        {(lane) => (
          <span class="flex w-84 shrink-0 flex-col gap-2 self-start rounded-xl border border-edge-frame bg-inset p-2">
            <span class="flex min-h-7 items-center gap-2 px-2 pt-1 pb-2">
              <Circle size={4} />
              <Line size="sm" width={lane % 2 === 0 ? 96 : 72} />
              <Line size="xs" width={12} />
              <Box radius="sm" class="ml-auto size-5" />
            </span>
            <For each={cards(lane)}>
              {() => <Box radius="lg" class="h-20 w-full" />}
            </For>
          </span>
        )}
      </For>
    </PresetRoot>
  );
}

export type SkeletonDocPageVariant = 'md' | 'paged' | 'pdf';

function PageSheet() {
  return (
    <span class="flex aspect-[8.5/11] w-full flex-col gap-4 rounded-sm border border-edge-muted p-[8%]">
      <Line size="lg" width="1/2" />
      <Text lines={5} size="sm" />
      <Text lines={4} size="sm" />
    </span>
  );
}

/** A document in its reading column: title, property pills, paragraphs. */
function DocPage(
  props: SkeletonPresetProps & {
    variant?: SkeletonDocPageVariant;
    wide?: boolean;
  }
) {
  const variant = () => props.variant ?? 'md';
  return (
    <PresetRoot
      name="DocPage"
      label={props.label}
      delay={props.delay}
      class={cn('size-full min-h-0 overflow-hidden', props.class)}
    >
      <Show when={variant() === 'md'}>
        <span class={cn('block', props.wide ? 'markdown-wide-gutter' : 'px-6')}>
          <span
            class={cn(
              'mx-auto flex flex-col gap-3 pt-12 touch:pt-6',
              !props.wide && 'markdown-reading-column'
            )}
          >
            <Line size="title" width="2/5" />
            <Text widths={['4/5', '3/4', '1/2']} />
            <Text widths={['3/4', '2/5']} />
          </span>
        </span>
      </Show>
      <Show when={variant() !== 'md'}>
        <span class="mx-auto flex w-full max-w-3xl flex-col gap-6 px-6 py-8">
          <PageSheet />
          <Show when={variant() === 'pdf'}>
            <PageSheet />
          </Show>
        </span>
      </Show>
    </PresetRoot>
  );
}

export type SkeletonEditorFrameProps = SkeletonPresetProps & {
  top?: JSX.Element;
  left?: JSX.Element;
  right?: JSX.Element;
  canvas?: JSX.Element;
  bottom?: JSX.Element;
};

/** An editor's frame: toolbar, side rails, the canvas, and a status bar. */
function EditorFrame(props: SkeletonEditorFrameProps) {
  return (
    <PresetRoot
      name="EditorFrame"
      label={props.label}
      delay={props.delay}
      class={cn('flex size-full min-h-0 flex-col overflow-hidden', props.class)}
    >
      <Show when={props.top}>
        <span class="flex shrink-0 items-center gap-2 p-2">{props.top}</span>
      </Show>
      <span class="flex min-h-0 flex-1">
        <Show when={props.left}>
          <span class="flex shrink-0 flex-col gap-2 overflow-hidden p-2">
            {props.left}
          </span>
        </Show>
        <span class="flex min-w-0 flex-1 items-center justify-center overflow-hidden p-4">
          {props.canvas}
        </span>
        <Show when={props.right}>
          <span class="flex shrink-0 flex-col gap-2 overflow-hidden p-2">
            {props.right}
          </span>
        </Show>
      </span>
      <Show when={props.bottom}>
        <span class="flex shrink-0 items-center gap-2 px-3 py-2">
          {props.bottom}
        </span>
      </Show>
    </PresetRoot>
  );
}

/** Media at its known aspect ratio (4:3 when unknown). */
function Media(
  props: SkeletonPresetProps & {
    aspect?: SkeletonAspect;
    radius?: SkeletonRadius;
  }
) {
  return (
    <PresetRoot
      name="Media"
      label={props.label}
      delay={props.delay}
      class={cn('w-full', props.class)}
    >
      <Box
        aspect={props.aspect ?? '4/3'}
        radius={props.radius ?? 'md'}
        class="w-full"
      />
    </PresetRoot>
  );
}

/** An inline mention chip: icon and a short name, safe inside running text. */
function Chip(props: SkeletonPresetProps) {
  return (
    <PresetRoot
      name="Chip"
      label={props.label}
      delay={props.delay}
      class={cn(
        'inline-flex max-w-full items-center gap-1 px-0.5 align-middle',
        props.class
      )}
    >
      <Box radius="sm" class="size-3.5" />
      <Line size="sm" class="w-[8ch]" />
    </PresetRoot>
  );
}

/** Side-panel section rows: a label and a value each. */
function Section(props: SkeletonPresetProps & { count?: number }) {
  const rows = () => Array.from({ length: props.count ?? 1 }, (_, i) => i);
  return (
    <PresetRoot
      name="Section"
      label={props.label}
      delay={props.delay}
      class={cn('flex flex-col px-2 py-1', props.class)}
    >
      <For each={rows()}>
        {(index) => (
          <span class="flex items-center gap-4">
            <Line size="xs" width="1/4" />
            <Line size="sm" width={rowWidth(index + 2)} class="flex-1" />
          </span>
        )}
      </For>
    </PresetRoot>
  );
}

/** A breadcrumb item: icon and name at the breadcrumb height. */
function Breadcrumb(props: SkeletonPresetProps) {
  return (
    <PresetRoot
      name="Breadcrumb"
      label={props.label}
      delay={props.delay}
      class={cn('flex h-7 min-w-0 items-center gap-1.5 px-1', props.class)}
    >
      <Box radius="sm" class="size-4" />
      <Line size="sm" width={96} />
    </PresetRoot>
  );
}

const CALENDAR_HOURS = Array.from({ length: 12 }, (_, i) => i);

export type SkeletonCalendarGridProps = SkeletonPresetProps & {
  dayCount?: number;
  showDayHeader?: boolean;
  showAllDaySlot?: boolean;
};

/** A time-grid calendar: day headers, the all-day row, hours, two events. */
function CalendarGrid(props: SkeletonCalendarGridProps) {
  const days = () =>
    Array.from(
      { length: Math.max(1, Math.floor(props.dayCount ?? 1)) },
      (_, i) => i
    );
  const columns = () => `3rem repeat(${days().length}, minmax(0, 1fr))`;
  return (
    <PresetRoot
      name="CalendarGrid"
      label={props.label}
      delay={props.delay}
      class={cn(
        'flex size-full min-h-0 min-w-0 flex-col overflow-hidden',
        props.class
      )}
    >
      <Show when={props.showDayHeader !== false}>
        <span
          class="grid shrink-0 border-b border-border-tertiary"
          style={{ 'grid-template-columns': columns() }}
        >
          <span />
          <For each={days()}>
            {() => (
              <span class="flex h-14 flex-col items-center justify-center gap-1 border-l border-border-tertiary">
                <Line size="xs" width={40} />
                <Circle size={6} />
              </span>
            )}
          </For>
        </span>
      </Show>
      <Show when={props.showAllDaySlot !== false}>
        <span
          class="grid shrink-0 border-b border-border-tertiary"
          style={{ 'grid-template-columns': columns() }}
        >
          <span class="flex h-12 items-center justify-end pr-2">
            <Line size="xs" width={28} />
          </span>
          <For each={days()}>
            {() => (
              <span class="h-12 border-l border-border-tertiary px-1 py-2">
                <Box radius="sm" class="h-5 w-1/3" />
              </span>
            )}
          </For>
        </span>
      </Show>
      <span class="flex min-h-0 flex-1 overflow-hidden">
        <span class="flex w-12 shrink-0 flex-col">
          <For each={CALENDAR_HOURS}>
            {(hour) => (
              <span class="relative min-h-8 flex-1 border-t border-border-tertiary first:border-t-0">
                <Line
                  size="xs"
                  width={hour % 2 === 0 ? 20 : 28}
                  class="absolute -top-2 right-2"
                />
              </span>
            )}
          </For>
        </span>
        <span
          class="grid min-w-0 flex-1"
          style={{
            'grid-template-columns': `repeat(${days().length}, minmax(0, 1fr))`,
          }}
        >
          <For each={days()}>
            {(day) => (
              <span class="relative flex min-w-0 flex-col border-l border-border-tertiary">
                <For each={CALENDAR_HOURS}>
                  {() => (
                    <span class="min-h-8 flex-1 border-t border-border-tertiary first:border-t-0" />
                  )}
                </For>
                <Show when={day % 2 === 0}>
                  <Box class="absolute inset-x-1 top-[18%] h-[14%]" />
                </Show>
                <Show when={days().length === 1}>
                  <Box class="absolute inset-x-1 top-[54%] h-[9%]" />
                </Show>
              </span>
            )}
          </For>
        </span>
      </span>
    </PresetRoot>
  );
}

/**
 * Content loading placeholders, composed to the loaded layout.
 * @do Compose presets or atoms into the shape of the content that replaces them.
 * @do Give every standalone skeleton a label naming what loads.
 * @dont Use spinners, "Loading…" text, pulses, or other fills for content.
 * @dont Put atoms outside a Root.
 */
export const Skeleton = {
  Root,
  Line,
  Text,
  Circle,
  Box,
  Row,
  List,
  Pane,
  Table,
  Board,
  DocPage,
  EditorFrame,
  Media,
  Chip,
  Section,
  Breadcrumb,
  CalendarGrid,
};
