import type { DevtoolsClient, DevtoolsEvent, Level } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { throttle } from '@solid-primitives/scheduled';
import { Button, cn, Input } from '@ui';
import { format } from 'date-fns';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { match } from 'ts-pattern';
import { Virtualizer } from 'virtua/solid';
import { JsonTree } from './JsonTree';

/** A column after the name: a field of `data` such as `ms`. */
export type EventColumn = {
  header: string;
  cell: (event: DevtoolsEvent) => JSX.Element;
  /** Places the column, such as its width. Default `w-16`. */
  class?: string;
};

/** How a table shows the name column, such as `Kind` at a fixed width. */
type NameColumn = {
  /** Default `Name`. */
  header?: string;
  /** Places the column. Default: the width the other columns leave. */
  class?: string;
};

const LEVELS: Level[] = ['debug', 'info', 'warn', 'error'];
/** The view keeps this many of the newest events. */
const MAX_EVENTS = 10_000;
/** New events reach the view at most this often, in ms. */
const FLUSH_MS = 50;

const searchTexts = new WeakMap<DevtoolsEvent, string>();

/** The text that the search reads: the event's name and its `data` as JSON. */
function searchText(event: DevtoolsEvent): string {
  let text = searchTexts.get(event);
  if (text === undefined) {
    text = `${event.name}\n${JSON.stringify(event.data) ?? ''}`.toLowerCase();
    searchTexts.set(event, text);
  }
  return text;
}

function EventRow(props: {
  event: DevtoolsEvent;
  name?: NameColumn;
  columns: EventColumn[];
  open: boolean;
  onToggle: () => void;
  marked: boolean;
  onSelect?: (event: DevtoolsEvent) => void;
}) {
  const hasData = () => props.event.data !== undefined;

  return (
    <div
      role="listitem"
      data-testid="devtools-event-row"
      data-marked={props.marked ? '' : undefined}
      class={cn('border-b border-edge-muted', props.marked && 'bg-accent/10')}
    >
      <button
        type="button"
        class="flex w-full items-center gap-2 px-2 py-0.5 text-left not-disabled:hover:bg-button-tertiary-hover"
        aria-expanded={hasData() ? props.open : undefined}
        disabled={!hasData() && !props.onSelect}
        onClick={() => {
          props.onSelect?.(props.event);
          props.onToggle();
        }}
      >
        <CaretDownIcon
          class={cn(
            'size-3 shrink-0 text-ink-muted',
            !props.open && '-rotate-90',
            !hasData() && 'invisible'
          )}
          aria-hidden="true"
        />
        <span class="w-24 shrink-0 tabular-nums text-ink-muted">
          {format(props.event.at, 'HH:mm:ss.SSS')}
        </span>
        <span
          class={cn(
            'w-10 shrink-0',
            match(props.event.level)
              .with('error', () => 'text-failure')
              .with('warn', () => 'text-alert')
              .with('info', 'debug', () => 'text-ink-muted')
              .exhaustive()
          )}
        >
          {props.event.level}
        </span>
        <span class={cn('min-w-0 flex-1 truncate', props.name?.class)}>
          {props.event.name}
        </span>
        <For each={props.columns}>
          {(column) => (
            <span class={cn('w-16 shrink-0 truncate', column.class)}>
              {column.cell(props.event)}
            </span>
          )}
        </For>
      </button>
      <Show when={props.open && hasData()}>
        <JsonTree value={props.event.data ?? null} class="py-1 pl-7 pr-2" />
      </Show>
    </div>
  );
}

/**
 * The events of one source, newest first: the buffered ones, then each new
 * one as it is reported. Pause holds the view; the events that arrive
 * meanwhile show on Resume. Clear empties the view, not the source's buffer:
 * a tab whose source can empty its buffer does that in `onClear`.
 */
export function EventTable(props: {
  client: DevtoolsClient;
  source: string;
  name?: NameColumn;
  columns?: EventColumn[];
  /** Called with the event of a clicked row. The click also shows its `data`. */
  onSelect?: (event: DevtoolsEvent) => void;
  /** The rows to mark, such as the events that a replay has passed. */
  marked?: (event: DevtoolsEvent) => boolean;
  /** With it, only the events that it accepts show. */
  filter?: (event: DevtoolsEvent) => boolean;
  /**
   * More controls for the toolbar. `rows` is what the filters let through,
   * newest first.
   */
  toolbar?: (rows: Accessor<DevtoolsEvent[]>) => JSX.Element;
  onClear?: () => void;
}) {
  const [events, setEvents] = createSignal<DevtoolsEvent[]>([]);
  const [view, setView] = createStore({
    levels: { debug: true, info: true, warn: true, error: true },
    search: '',
    paused: false,
    /** The `seq` of each row that shows its `data`. */
    open: {} as Record<number, boolean>,
  });
  const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();
  /** Away from the top, new events must not move the rows being read. */
  const [scrolled, setScrolled] = createSignal(false);

  /** New events that the view does not show yet. */
  let waiting: DevtoolsEvent[] = [];

  const flush = throttle(() => {
    if (view.paused || waiting.length === 0) return;
    const arrived = waiting;
    waiting = [];
    setEvents((shown) => [...shown, ...arrived].slice(-MAX_EVENTS));
  }, FLUSH_MS);

  onCleanup(
    props.client.subscribe(props.source, (event) => {
      waiting.push(event);
      // A long pause must not hold every event of the session.
      if (waiting.length > 2 * MAX_EVENTS) waiting = waiting.slice(-MAX_EVENTS);
      flush();
    })
  );

  const load = async () => {
    const buffered = await props.client.events(props.source);
    // An event reported during the read can be in the buffer and also live.
    const last = buffered.at(-1)?.seq ?? Number.NEGATIVE_INFINITY;
    waiting = waiting.filter((event) => event.seq > last);
    setEvents((shown) =>
      [...buffered, ...shown.filter((event) => event.seq > last)].slice(
        -MAX_EVENTS
      )
    );
  };
  fireAndForget(load(), 'devtools');

  const rows = createMemo(() => {
    const needle = view.search.trim().toLowerCase();
    return events()
      .filter(
        (event) =>
          view.levels[event.level] &&
          (props.filter?.(event) ?? true) &&
          (needle === '' || searchText(event).includes(needle))
      )
      .reverse();
  });

  const clear = () => {
    waiting = [];
    setEvents([]);
    setView('open', reconcile({}));
    setScrolled(false);
    props.onClear?.();
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col text-xs">
      <div class="flex shrink-0 flex-wrap items-center gap-1 border-b border-edge-muted p-1">
        <For each={LEVELS}>
          {(level) => (
            <Button
              variant="ghost"
              size="xs"
              aria-pressed={view.levels[level]}
              onClick={() => setView('levels', level, (shown) => !shown)}
            >
              {level}
            </Button>
          )}
        </For>
        <Input
          type="search"
          size="xs"
          class="min-w-24 flex-1"
          placeholder="Search name and data"
          aria-label="Search events"
          value={view.search}
          onInput={(event) => setView('search', event.currentTarget.value)}
        />
        <span
          data-testid="devtools-event-count"
          class="px-1 tabular-nums text-ink-muted"
        >
          {rows().length} of {events().length}
        </span>
        <Button
          variant="ghost"
          size="xs"
          onClick={() => {
            setView('paused', (paused) => !paused);
            flush();
          }}
        >
          {view.paused ? 'Resume' : 'Pause'}
        </Button>
        <Button variant="ghost" size="xs" onClick={clear}>
          Clear
        </Button>
        {props.toolbar?.(rows)}
      </div>
      <div class="flex shrink-0 gap-2 border-b border-edge-muted px-2 py-0.5 pl-7 text-ink-muted">
        <span class="w-24 shrink-0">Time</span>
        <span class="w-10 shrink-0">Level</span>
        <span class={cn('min-w-0 flex-1', props.name?.class)}>
          {props.name?.header ?? 'Name'}
        </span>
        <For each={props.columns}>
          {(column) => (
            <span class={cn('w-16 shrink-0 truncate', column.class)}>
              {column.header}
            </span>
          )}
        </For>
      </div>
      <div
        ref={setScrollRoot}
        role="list"
        aria-label="Events"
        class="min-h-0 flex-1 overflow-auto font-mono"
      >
        <Show
          when={rows().length > 0}
          fallback={<p class="p-2 font-sans text-ink-muted">No events.</p>}
        >
          <Virtualizer
            data={rows()}
            scrollRef={scrollRoot()}
            shift={scrolled()}
            onScroll={(offset) => setScrolled(offset > 0)}
          >
            {(event) => (
              <EventRow
                event={event}
                name={props.name}
                columns={props.columns ?? []}
                open={view.open[event.seq] ?? false}
                onToggle={() => setView('open', event.seq, (open) => !open)}
                marked={props.marked?.(event) ?? false}
                onSelect={props.onSelect}
              />
            )}
          </Virtualizer>
        </Show>
      </div>
    </div>
  );
}
