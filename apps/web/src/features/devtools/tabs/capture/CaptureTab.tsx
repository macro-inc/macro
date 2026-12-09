import type { DevtoolsClient } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { humanFileSize } from '@core/util/humanFileSize';
import { downloadFile } from '@filesystem/download';
import { Button, Skeleton, ToggleSwitch } from '@ui';
import { format } from 'date-fns';
import { ResultAsync } from 'neverthrow';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { CAPTURE_SOURCE, type CaptureMode } from '../../core/capture';
import { createCaptureSnapshot } from './capture-snapshot';
import { CapturePicker, CaptureReplay } from './OpenCapture';
import { RecordingDot } from './RecordingMark';

const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

/**
 * The page's session recording: the switch that turns it on, how much is
 * buffered, and the buttons that save it with every source's state as one
 * capture file.
 */
function RecordAndSave(props: { client: DevtoolsClient }) {
  const { snapshot, reload } = createCaptureSnapshot(props.client);
  const [failure, setFailure] = createSignal<string>();

  const setRecording = async (on: boolean) => {
    const result = await ResultAsync.fromPromise(
      props.client.act(CAPTURE_SOURCE, 'setRecording', on),
      errorMessage
    );
    setFailure(result.isErr() ? result.error : undefined);
    await reload();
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
          <div class="flex shrink-0 flex-col items-start gap-3 p-3">
            <ToggleSwitch
              size="sm"
              label="Record"
              class="touch:min-h-11"
              checked={shown().recording}
              onChange={(on) => fireAndForget(setRecording(on), 'devtools')}
            />
            <p
              data-testid="capture-recording-status"
              class="flex items-center gap-1.5 text-ink-muted"
            >
              <Show
                when={shown().recording}
                fallback="Not recording. Turn Record on to add a session recording to saved files."
              >
                <RecordingDot />
                Recording this session. It stays on, across visits, until you
                turn Record off.
              </Show>
            </p>
            <p data-testid="capture-buffer" class="text-ink-muted">
              {Math.floor(shown().seconds / 60)} min {shown().seconds % 60} s
              buffered, {shown().events} events, {humanFileSize(shown().bytes)}
            </p>
            <div class="flex flex-wrap items-center gap-2">
              <Button
                size="xs"
                onClick={() => fireAndForget(save('recording'), 'devtools')}
              >
                Save capture
              </Button>
              <Button
                variant="secondary"
                size="xs"
                onClick={() => fireAndForget(save('snapshot'), 'devtools')}
              >
                Save snapshot
              </Button>
            </div>
            <p class="text-ink-muted">
              The file holds what was on screen and what the app logged. Handle
              it like customer data.
            </p>
            <Show when={failure()}>
              {(message) => <p class="text-failure">Failed: {message()}</p>}
            </Show>
          </div>
        )}
      </Match>
    </Switch>
  );
}

/**
 * Both halves of a capture. On the page's client: record and save on top,
 * open a capture file below. On an opened capture file's client: its replay,
 * which has no page to record or save.
 */
export default function CaptureTab(props: { client: DevtoolsClient }) {
  return (
    <Show
      when={props.client.kind !== 'file'}
      fallback={<CaptureReplay client={props.client} />}
    >
      <div class="flex min-h-0 flex-1 flex-col overflow-auto text-xs">
        <RecordAndSave client={props.client} />
        <CapturePicker />
      </div>
    </Show>
  );
}
