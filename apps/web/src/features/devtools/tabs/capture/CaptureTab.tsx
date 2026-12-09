import type { DevtoolsClient } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { humanFileSize } from '@core/util/humanFileSize';
import { downloadFile } from '@filesystem/download';
import { Button, Skeleton, ToggleSwitch } from '@ui';
import { format } from 'date-fns';
import { ResultAsync } from 'neverthrow';
import { createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import type { z } from 'zod';
import {
  CAPTURE_SOURCE,
  type CaptureMode,
  captureSnapshotSchema,
} from '../../core/capture';

const REFRESH_MS = 1000;

type CaptureSnapshot = z.infer<typeof captureSnapshotSchema>;

const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

/**
 * The session recording: a switch to pause it, how much is buffered, and the
 * buttons that save it with every source's state as one capture file.
 */
export default function CaptureTab(props: { client: DevtoolsClient }) {
  // `unavailable`: the client has no capture snapshot this tab can read.
  const [snapshot, setSnapshot] = createSignal<
    CaptureSnapshot | 'loading' | 'unavailable'
  >('loading');
  const [failure, setFailure] = createSignal<string>();
  // A capture file has no page to record or save.
  const canAct = () => props.client.kind !== 'file';

  const load = async () => {
    const read = await ResultAsync.fromPromise(
      props.client.snapshot(CAPTURE_SOURCE),
      errorMessage
    );
    const parsed = captureSnapshotSchema.safeParse(read.unwrapOr(null));
    setSnapshot(parsed.success ? parsed.data : 'unavailable');
  };
  fireAndForget(load(), 'devtools');
  // The buffer grows while the tab is open. A capture file's does not.
  if (canAct()) {
    const timer = setInterval(
      () => fireAndForget(load(), 'devtools'),
      REFRESH_MS
    );
    onCleanup(() => clearInterval(timer));
  }

  const setRecording = async (on: boolean) => {
    const result = await ResultAsync.fromPromise(
      props.client.act(CAPTURE_SOURCE, 'setRecording', on),
      errorMessage
    );
    setFailure(result.isErr() ? result.error : undefined);
    await load();
  };

  const save = async (mode: CaptureMode) => {
    const result = await ResultAsync.fromPromise(
      props.client.act(CAPTURE_SOURCE, 'export', { mode }),
      errorMessage
    );
    setFailure(result.isErr() ? result.error : undefined);
    if (result.isErr()) return;

    await downloadFile(
      new Blob([JSON.stringify(result.value)], { type: 'application/json' }),
      `macro-capture-${format(new Date(), 'yyyyMMdd-HHmmss')}.json`
    );
  };

  const loaded = () => {
    const shown = snapshot();
    return typeof shown === 'string' ? undefined : shown;
  };

  return (
    <Switch>
      <Match when={snapshot() === 'loading'}>
        <Skeleton.Root label="Loading capture">
          <Skeleton.Text lines={4} class="p-3" />
        </Skeleton.Root>
      </Match>
      <Match when={snapshot() === 'unavailable'}>
        <p class="p-3 text-sm text-ink-muted">
          This client has no session recording to show.
        </p>
      </Match>
      <Match when={loaded()}>
        {(shown) => (
          <div class="flex min-h-0 flex-1 flex-col items-start gap-3 overflow-auto p-3 text-xs">
            <ToggleSwitch
              size="sm"
              label="Record"
              class="touch:min-h-11"
              checked={shown().recording}
              disabled={!canAct()}
              onChange={(on) => fireAndForget(setRecording(on), 'devtools')}
            />
            <p data-testid="capture-buffer" class="text-ink-muted">
              {Math.floor(shown().seconds / 60)} min {shown().seconds % 60} s
              buffered, {shown().events} events, {humanFileSize(shown().bytes)}
            </p>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                size="xs"
                disabled={!canAct()}
                onClick={() => fireAndForget(save('recording'), 'devtools')}
              >
                Save capture
              </Button>
              <Button
                variant="secondary"
                size="xs"
                disabled={!canAct()}
                onClick={() => fireAndForget(save('snapshot'), 'devtools')}
              >
                Save snapshot
              </Button>
            </div>
            <p class="text-ink-muted">
              The file holds what was on screen and what the app logged. Handle
              it like customer data.
            </p>
            <Show when={!canAct()}>
              <p class="text-ink-muted">
                A capture file cannot record or save.
              </p>
            </Show>
            <Show when={failure()}>
              {(message) => <p class="text-failure">Failed: {message()}</p>}
            </Show>
          </div>
        )}
      </Match>
    </Switch>
  );
}
