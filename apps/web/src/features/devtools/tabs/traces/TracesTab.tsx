import type { DevtoolsClient, DevtoolsEvent } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import CopyIcon from '@icon/system/regular/copy.svg';
import type { LocalSpan } from '@macro-inc/observability/web';
import { Key } from '@solid-primitives/keyed';
import { throttle } from '@solid-primitives/scheduled';
import { Button, CopyButton, cn, Input } from '@ui';
import { format } from 'date-fns';
import { createMemo, createSignal, For, onCleanup, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { Virtualizer } from 'virtua/solid';
import { JsonTree } from '../../components/JsonTree';
import {
  formatMs,
  groupTraces,
  spanSchema,
  TRACES_SOURCE,
  type Trace,
  type TracesSnapshot,
  tracesSnapshotSchema,
  waterfallRows,
} from '../../core/traces';

/** The view keeps this many of the newest spans. */
const MAX_SPANS = 5000;
/** New spans reach the view at most this often, in ms. */
const FLUSH_MS = 250;

function spansOf(events: DevtoolsEvent[]): LocalSpan[] {
  return events.flatMap((event) => {
    const parsed = spanSchema.safeParse(event.data);
    return parsed.success ? [parsed.data] : [];
  });
}

/** A trace gains spans at its end and loses them at its start, nowhere else. */
const sameSpans = (a: Trace, b: Trace) =>
  a.spans.length === b.spans.length &&
  a.spans[0] === b.spans[0] &&
  a.spans.at(-1) === b.spans.at(-1);

function SamplingLine(props: { snapshot: TracesSnapshot }) {
  return (
    <p class="shrink-0 border-b border-edge-muted px-2 py-0.5 text-ink-muted">
      Export is {props.snapshot.exportOn ? 'on' : 'off'}. Spans of a dropped
      class do not show.
      <For each={Object.entries(props.snapshot.sampling)}>
        {([name, sampling]) => (
          <span class={cn('ml-2', !sampling.kept && 'text-alert')}>
            {name}: {Math.round(sampling.rate * 100)}%,{' '}
            {sampling.kept ? 'kept' : 'dropped'}
          </span>
        )}
      </For>
    </p>
  );
}

/**
 * The app's own traces: the spans the tracing provider reported, grouped by
 * trace id. A trace opens as a waterfall, and a span shows its attributes.
 */
export default function TracesTab(props: { client: DevtoolsClient }) {
  const [spans, setSpans] = createSignal<LocalSpan[]>([]);
  const [search, setSearch] = createSignal('');
  const [selected, setSelected] = createStore<{
    traceId?: string;
    spanId?: string;
  }>({});
  const [snapshot, setSnapshot] = createSignal<TracesSnapshot>();
  const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();

  /** Live events that the view does not show yet. */
  let waiting: DevtoolsEvent[] = [];
  // Live events wait for the buffered ones, so no span shows twice.
  let loaded = false;

  const flush = throttle(() => {
    if (!loaded || waiting.length === 0) return;
    const arrived = spansOf(waiting);
    waiting = [];
    setSpans((shown) => [...shown, ...arrived].slice(-MAX_SPANS));
  }, FLUSH_MS);

  onCleanup(
    props.client.subscribe(TRACES_SOURCE, (event) => {
      waiting.push(event);
      // A read that never answers must not hold every span of the session.
      if (waiting.length > 2 * MAX_SPANS) waiting = waiting.slice(-MAX_SPANS);
      flush();
    })
  );

  const load = async () => {
    try {
      const buffered = await props.client.events(TRACES_SOURCE);
      const last = buffered.at(-1)?.seq ?? Number.NEGATIVE_INFINITY;
      waiting = waiting.filter((event) => event.seq > last);
      setSpans(spansOf(buffered).slice(-MAX_SPANS));
    } finally {
      loaded = true;
      flush();
    }
  };
  const loadSnapshot = async () => {
    const parsed = tracesSnapshotSchema.safeParse(
      await props.client.snapshot(TRACES_SOURCE)
    );
    if (parsed.success) setSnapshot(parsed.data);
  };
  fireAndForget(load(), 'devtools');
  fireAndForget(loadSnapshot(), 'devtools');

  // A trace with the same spans keeps its object, so its row and an open
  // waterfall stay mounted while other traces change.
  const traces = createMemo<Trace[]>((previous) => {
    const known = new Map(previous.map((trace) => [trace.traceId, trace]));
    return groupTraces(spans()).map((trace) => {
      const before = known.get(trace.traceId);
      return before && sameSpans(before, trace) ? before : trace;
    });
  }, []);
  const shownTraces = createMemo(() => {
    const needle = search().trim().toLowerCase();
    if (needle === '') return traces();
    return traces().filter((trace) =>
      trace.spans.some((span) => span.name.toLowerCase().includes(needle))
    );
  });
  const trace = createMemo(() =>
    traces().find((listed) => listed.traceId === selected.traceId)
  );
  const rows = createMemo(() => waterfallRows(trace()?.spans ?? []));
  const span = () =>
    trace()?.spans.find((listed) => listed.spanId === selected.spanId);

  /** Where a span's bar sits on its trace's time axis, in percent. */
  const bar = (shown: LocalSpan) => {
    const whole = trace()?.durationMs ?? 0;
    if (whole <= 0) return { left: '0%', width: '100%' };
    const start = shown.startMs - (trace()?.startMs ?? 0);
    return {
      left: `${(start / whole) * 100}%`,
      width: `${(shown.durationMs / whole) * 100}%`,
    };
  };

  const clear = async () => {
    await props.client.act(TRACES_SOURCE, 'clear');
    waiting = [];
    setSpans([]);
    setSelected({ traceId: undefined, spanId: undefined });
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col overflow-auto text-xs">
      <div class="flex shrink-0 items-center gap-1 border-b border-edge-muted p-1">
        <Input
          type="search"
          size="xs"
          class="min-w-24 flex-1"
          placeholder="Search span names"
          aria-label="Search traces"
          value={search()}
          onInput={(event) => setSearch(event.currentTarget.value)}
        />
        <span
          data-testid="devtools-trace-count"
          class="px-1 tabular-nums text-ink-muted"
        >
          {shownTraces().length} of {traces().length}
        </span>
        <Button
          variant="ghost"
          size="xs"
          // A capture file has no source to clear.
          disabled={props.client.kind === 'file'}
          onClick={() => fireAndForget(clear(), 'devtools')}
        >
          Clear
        </Button>
      </div>
      <Show when={snapshot()}>
        {(shown) => <SamplingLine snapshot={shown()} />}
      </Show>
      <div class="flex min-h-0 flex-1">
        <div
          ref={setScrollRoot}
          role="list"
          aria-label="Traces"
          class="min-h-0 w-2/5 max-w-80 shrink-0 overflow-auto border-r border-edge-muted"
        >
          <Show
            when={shownTraces().length > 0}
            fallback={<p class="p-2 text-ink-muted">No traces.</p>}
          >
            <Virtualizer data={shownTraces()} scrollRef={scrollRoot()}>
              {(listed) => (
                <div role="listitem" class="border-b border-edge-muted">
                  <button
                    type="button"
                    class={cn(
                      'flex w-full flex-col px-2 py-0.5 text-left hover:bg-button-tertiary-hover',
                      listed.traceId === selected.traceId && 'bg-accent/10'
                    )}
                    aria-current={listed.traceId === selected.traceId}
                    onClick={() =>
                      setSelected({
                        traceId: listed.traceId,
                        spanId: undefined,
                      })
                    }
                  >
                    <span class="flex items-center gap-1">
                      <Show when={listed.failed}>
                        <span
                          role="img"
                          aria-label="A span failed"
                          class="size-1.5 shrink-0 rounded-full bg-failure"
                        />
                      </Show>
                      <span class="min-w-0 flex-1 truncate font-mono">
                        {listed.name}
                      </span>
                      <span class="shrink-0 tabular-nums">
                        {formatMs(listed.durationMs)}
                      </span>
                    </span>
                    <span class="flex justify-between tabular-nums text-ink-muted">
                      <span>{format(listed.startMs, 'HH:mm:ss.SSS')}</span>
                      <span>
                        {listed.spans.length}{' '}
                        {listed.spans.length === 1 ? 'span' : 'spans'}
                      </span>
                    </span>
                  </button>
                </div>
              )}
            </Virtualizer>
          </Show>
        </div>
        <Show
          when={trace()}
          fallback={<p class="p-2 text-ink-muted">Select a trace.</p>}
        >
          {(shown) => (
            <div class="flex min-h-0 min-w-0 flex-1 flex-col">
              <div class="flex shrink-0 items-center gap-1 border-b border-edge-muted py-0.5 pl-2 pr-1">
                <span class="min-w-0 flex-1 truncate font-mono text-ink-muted">
                  trace {shown().traceId}
                </span>
                <CopyButton
                  variant="ghost"
                  size="icon-xs"
                  aria-label="Copy trace id"
                  tooltip="Copy trace id"
                  icon={<CopyIcon class="size-3" />}
                  onClick={() => navigator.clipboard.writeText(shown().traceId)}
                />
              </div>
              <div
                role="tree"
                aria-label="Spans"
                class="min-h-0 flex-1 overflow-auto font-mono"
              >
                {/* By span id: a row stays mounted when its trace gains a span. */}
                <Key each={rows()} by={(row) => row.span.spanId}>
                  {(row) => (
                    <button
                      type="button"
                      role="treeitem"
                      aria-level={row().depth + 1}
                      aria-selected={row().span.spanId === selected.spanId}
                      class={cn(
                        'flex w-full items-center gap-2 px-2 py-0.5 text-left hover:bg-button-tertiary-hover',
                        row().span.spanId === selected.spanId && 'bg-accent/10'
                      )}
                      onClick={() => setSelected('spanId', row().span.spanId)}
                    >
                      <span
                        class={cn(
                          'w-2/5 shrink-0 truncate',
                          row().span.status === 'error' && 'text-failure'
                        )}
                        style={{ 'padding-left': `${row().depth * 12}px` }}
                      >
                        {row().span.name}
                      </span>
                      <span class="relative h-3 min-w-0 flex-1">
                        <span
                          data-testid="devtools-span-bar"
                          class={cn(
                            'absolute inset-y-0 min-w-0.5 rounded-xs',
                            row().span.status === 'error'
                              ? 'bg-failure'
                              : 'bg-accent'
                          )}
                          style={bar(row().span)}
                        />
                      </span>
                      <span class="w-16 shrink-0 text-right tabular-nums text-ink-muted">
                        {formatMs(row().span.durationMs)}
                      </span>
                    </button>
                  )}
                </Key>
              </div>
              <Show when={span()}>
                {(detail) => (
                  <div
                    data-testid="devtools-span-detail"
                    class="max-h-1/2 shrink-0 overflow-auto border-t border-edge-muted p-2"
                  >
                    <p class="text-ink-muted">
                      <span class="font-medium text-ink">{detail().name}</span>
                      {` · ${detail().status} · span ${detail().spanId}`}
                    </p>
                    <h3 class="mt-1 font-medium text-ink-muted">Attributes</h3>
                    <JsonTree value={detail().attributes} />
                    <h3 class="mt-1 font-medium text-ink-muted">Events</h3>
                    <JsonTree value={detail().events} />
                  </div>
                )}
              </Show>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
