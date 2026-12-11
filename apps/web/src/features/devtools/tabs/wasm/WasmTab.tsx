import type { DevtoolsClient, DevtoolsEvent } from '@app/lib/devtools';
import { WASM_SOURCE, type WasmSnapshot } from '@app/lib/devtools/wasm';
import { fireAndForget } from '@core/util/fireAndForget';
import { humanFileSize } from '@core/util/humanFileSize';
import { throttle } from '@solid-primitives/scheduled';
import { cn, TruncatedText } from '@ui';
import { createSignal, For, Index, onCleanup, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { type EventColumn, EventTable } from '../../components/EventTable';

/** A `remote` or `file` client can come from a build with another snapshot. */
const snapshotSchema = z.object({
  engines: z.array(
    z.object({
      engine: z.string(),
      status: z.enum(['not loaded', 'loading', 'ready', 'failed']),
      loadMs: z.number().nullable(),
      bytes: z.number().nullable(),
      thread: z.enum(['main', 'worker']).nullable(),
      calls: z.number(),
      errors: z.number(),
      medianMs: z.number().nullable(),
      maxMs: z.number().nullable(),
      lastError: z.string().nullable(),
    })
  ),
}) satisfies z.ZodType<WasmSnapshot>;

/** The rows follow new events at most this often, in ms. */
const REFRESH_MS = 250;
const UNKNOWN = '–';

const milliseconds = (ms: number | null) =>
  ms === null ? UNKNOWN : `${ms} ms`;
const fileSize = (bytes: number | null) =>
  bytes === null ? UNKNOWN : humanFileSize(bytes);

/** A text or number field of the event's `data`, such as `engine` or `ms`. */
function field(event: DevtoolsEvent, key: string): string | number | undefined {
  const data = event.data;
  if (data === null || typeof data !== 'object' || Array.isArray(data)) return;
  const value = data[key];
  return typeof value === 'string' || typeof value === 'number'
    ? value
    : undefined;
}

const EVENT_COLUMNS: EventColumn[] = [
  { header: 'Engine', cell: (event) => field(event, 'engine'), class: 'w-28' },
  { header: 'Op', cell: (event) => field(event, 'op'), class: 'w-32' },
  { header: 'ms', cell: (event) => field(event, 'ms') },
];

const HEADERS = [
  'Engine',
  'Status',
  'Load',
  'Size',
  'Thread',
  'Calls',
  'Errors',
  'Median',
  'Max',
  'Last error',
];

/**
 * The wasm engines: a row per engine from the source's snapshot, and under it
 * the load and call events. Selecting an engine keeps only its events.
 */
export default function WasmTab(props: { client: DevtoolsClient }) {
  /** `undefined` when the client's snapshot is not one this tab can read. */
  const [engines, setEngines] = createSignal<WasmSnapshot['engines']>();
  const [selected, setSelected] = createSignal<string>();

  const refresh = async () => {
    const snapshot = await props.client.snapshot(WASM_SOURCE);
    setEngines(snapshotSchema.safeParse(snapshot).data?.engines);
  };
  fireAndForget(refresh(), 'devtools');

  // Each load and call changes a row.
  const refreshSoon = throttle(
    () => fireAndForget(refresh(), 'devtools'),
    REFRESH_MS
  );
  onCleanup(props.client.subscribe(WASM_SOURCE, refreshSoon));

  const ofSelected = () => {
    const engine = selected();
    if (engine === undefined) return undefined;
    return (event: DevtoolsEvent) => field(event, 'engine') === engine;
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col text-xs">
      <div class="max-h-1/2 shrink-0 overflow-auto border-b border-edge-muted">
        <Show
          when={engines()}
          fallback={
            <p class="p-2 text-ink-muted">
              This client has no engine rows. Its events show below.
            </p>
          }
        >
          {(rows) => (
            <table class="w-full text-left tabular-nums">
              <thead class="text-ink-muted">
                <tr>
                  <For each={HEADERS}>
                    {(header) => (
                      <th class="px-2 py-0.5 font-normal">{header}</th>
                    )}
                  </For>
                </tr>
              </thead>
              <tbody>
                {/* By position: a refresh keeps each row, and the focus in it. */}
                <Index each={rows()}>
                  {(row) => (
                    <tr
                      data-testid="devtools-engine-row"
                      class={cn(
                        'border-t border-edge-muted hover:bg-button-tertiary-hover',
                        selected() === row().engine &&
                          'bg-button-tertiary-hover'
                      )}
                      onClick={() =>
                        setSelected((engine) =>
                          engine === row().engine ? undefined : row().engine
                        )
                      }
                    >
                      <td class="px-2 py-0.5">
                        {/* The click reaches the row, which selects. */}
                        <button
                          type="button"
                          class="font-mono"
                          aria-pressed={selected() === row().engine}
                        >
                          {row().engine}
                        </button>
                      </td>
                      <td
                        class={cn(
                          'px-2',
                          match(row().status)
                            .with('failed', () => 'text-failure')
                            .with('loading', () => 'text-alert')
                            .with('not loaded', () => 'text-ink-muted')
                            .with('ready', () => undefined)
                            .exhaustive()
                        )}
                      >
                        {row().status}
                      </td>
                      <td class="px-2">{milliseconds(row().loadMs)}</td>
                      <td class="px-2">{fileSize(row().bytes)}</td>
                      <td class="px-2">{row().thread ?? UNKNOWN}</td>
                      <td class="px-2">{row().calls}</td>
                      <td
                        class={cn('px-2', row().errors > 0 && 'text-failure')}
                      >
                        {row().errors}
                      </td>
                      <td class="px-2">{milliseconds(row().medianMs)}</td>
                      <td class="px-2">{milliseconds(row().maxMs)}</td>
                      <td class="px-2">
                        <TruncatedText
                          class="block max-w-44"
                          text={row().lastError ?? ''}
                        />
                      </td>
                    </tr>
                  )}
                </Index>
              </tbody>
            </table>
          )}
        </Show>
      </div>
      <EventTable
        client={props.client}
        source={WASM_SOURCE}
        columns={EVENT_COLUMNS}
        filter={ofSelected()}
      />
    </div>
  );
}
