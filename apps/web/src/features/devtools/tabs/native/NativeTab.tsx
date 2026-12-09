import type { DevtoolsClient, DevtoolsEvent, Json } from '@app/lib/devtools';
import {
  type InvokeEventData,
  NATIVE_SOURCE,
} from '@app/lib/devtools/tauri-ipc-tap';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Skeleton } from '@ui';
import { ResultAsync } from 'neverthrow';
import { createSignal, Index, Match, Switch } from 'solid-js';
import { type EventColumn, EventTable } from '../../components/EventTable';
import { type NativeSnapshot, nativeSnapshotSchema } from '../../core/native';

/**
 * The field `key` of an `invoke` event's data. The value is unchecked: a
 * capture file may hold another shape than the source reports today.
 */
function invokeField(
  event: DevtoolsEvent,
  key: keyof InvokeEventData
): Json | undefined {
  const { data } = event;
  if (data === null || typeof data !== 'object' || Array.isArray(data))
    return undefined;
  return data[key];
}

function command(event: DevtoolsEvent): string {
  const cmd = invokeField(event, 'cmd');
  return typeof cmd === 'string' ? cmd : '';
}

function duration(event: DevtoolsEvent): string {
  const ms = invokeField(event, 'ms');
  return typeof ms === 'number' ? ms.toFixed(1) : '';
}

/** `ok`, or the code of the failure. */
function result(event: DevtoolsEvent): string {
  const ok = invokeField(event, 'ok');
  if (typeof ok !== 'boolean') return '';
  if (ok) return 'ok';
  const error = invokeField(event, 'error');
  return typeof error === 'string' ? error : 'failed';
}

const COLUMNS: EventColumn[] = [
  {
    header: 'Command',
    // The widest column: it takes the room that the fixed ones leave.
    class: 'w-auto min-w-0 flex-[3] shrink',
    cell: command,
  },
  { header: 'ms', class: 'w-12 text-right tabular-nums', cell: duration },
  { header: 'Result', class: 'w-28', cell: result },
];

const yesNo = (value: boolean) => (value ? 'yes' : 'no');
const orUnknown = (value: string | number | null) =>
  value === null ? 'unknown' : String(value);

function facts(shown: NativeSnapshot): [string, string][] {
  const { viewport, safeArea } = shown;
  return [
    ['Platform', `${shown.platform} (${shown.os})`],
    ['Native build', orUnknown(shown.nativeBuild)],
    ['Web version', orUnknown(shown.webVersion)],
    [
      'Bundle build',
      shown.bundleBuild === null ? 'none' : `${shown.bundleBuild}`,
    ],
    ['Bundle update', orUnknown(shown.bundleUpdate)],
    ['Size class', shown.sizeClass ?? 'none'],
    ['Mobile width', yesNo(shown.mobileWidth)],
    ['Touch device', yesNo(shown.touchDevice)],
    ['Viewport', `${viewport.width} × ${viewport.height}`],
    [
      'Safe area',
      `T ${safeArea.top} · R ${safeArea.right} · B ${safeArea.bottom} · L ${safeArea.left}`,
    ],
    ['Online', yesNo(shown.online)],
    ['Notifications', orUnknown(shown.notificationPermission)],
  ];
}

/** What the tab knows of the source's snapshot. */
type State =
  | { kind: 'loading' }
  /** The client has no native source, as a capture made in a browser. */
  | { kind: 'missing' }
  | { kind: 'failed' }
  | { kind: 'ready'; snapshot: NativeSnapshot };

/** The native side of the app: its state, and each Tauri IPC call. */
export default function NativeTab(props: { client: DevtoolsClient }) {
  const [state, setState] = createSignal<State>({ kind: 'loading' });

  let lastRead = 0;

  const refresh = async () => {
    lastRead += 1;
    const thisRead = lastRead;
    const read = await ResultAsync.fromPromise(
      props.client.snapshot(NATIVE_SOURCE),
      (error) => error
    );
    // A slow answer must not replace the one of a later Refresh.
    if (thisRead !== lastRead) return;

    if (read.isOk() && read.value === null) {
      setState({ kind: 'missing' });
      return;
    }
    const parsed = nativeSnapshotSchema.safeParse(read.unwrapOr(null));
    // A snapshot of another shape, as an older capture may hold, also fails.
    setState(
      parsed.success
        ? { kind: 'ready', snapshot: parsed.data }
        : { kind: 'failed' }
    );
  };
  fireAndForget(refresh(), 'devtools');

  const readySnapshot = () => {
    const shown = state();
    return shown.kind === 'ready' ? shown.snapshot : undefined;
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col text-xs">
      <section
        aria-label="Native state"
        class="flex max-h-1/2 shrink-0 items-start gap-2 overflow-auto border-b border-edge-muted p-2"
      >
        <Switch>
          <Match when={state().kind === 'loading'}>
            <Skeleton.Root label="Loading the native state" class="flex-1">
              <Skeleton.Text lines={3} />
            </Skeleton.Root>
          </Match>
          <Match when={state().kind === 'missing'}>
            <p class="flex-1 text-ink-muted">
              This client has no native state to show.
            </p>
          </Match>
          <Match when={state().kind === 'failed'}>
            <p class="flex-1 text-failure">
              The native state could not be read.
            </p>
          </Match>
          <Match when={readySnapshot()}>
            {(shown) => (
              <dl class="grid min-w-0 flex-1 grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-x-6 gap-y-0.5">
                <Index each={facts(shown())}>
                  {(fact) => (
                    <div
                      data-testid="native-fact"
                      class="flex min-w-0 justify-between gap-2"
                    >
                      <dt class="shrink-0 text-ink-muted">{fact()[0]}</dt>
                      <dd class="min-w-0 break-all text-right font-mono">
                        {fact()[1]}
                      </dd>
                    </div>
                  )}
                </Index>
              </dl>
            )}
          </Match>
        </Switch>
        <Button
          variant="ghost"
          size="xs"
          onClick={() => fireAndForget(refresh(), 'devtools')}
        >
          Refresh
        </Button>
      </section>
      <EventTable
        client={props.client}
        source={NATIVE_SOURCE}
        columns={COLUMNS}
      />
    </div>
  );
}
