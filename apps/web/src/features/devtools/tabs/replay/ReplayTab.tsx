import type { DevtoolsClient } from '@app/lib/devtools';
import { FileDropOverlay } from '@core/component/FileDropOverlay';
import { fileDrop } from '@core/directive/fileDrop';
import { fireAndForget } from '@core/util/fireAndForget';
import type { eventWithTime } from '@posthog/rrweb';
import { Button, Skeleton } from '@ui';
import { ResultAsync } from 'neverthrow';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { parseCapture } from '../../capture/capture-file';
import { createFileClient } from '../../capture/file-client';
import { EventTable } from '../../components/EventTable';
import {
  REPLAY_SOURCE,
  replaySnapshotSchema,
  STILL_EVENTS,
} from '../../core/replay';
import { useDevtoolsShell } from '../../primitives/shell';
import { Recording, TIMELINE_COLUMNS } from './Recording';

// Keeps the directive's import: TypeScript does not see `use:fileDrop` use it.
false && fileDrop;

/** Choose or drop a capture file. A file that parses opens in every tab. */
function CapturePicker() {
  const shell = useDevtoolsShell();
  const [dragging, setDragging] = createSignal(false);
  const [failure, setFailure] = createSignal<string>();
  let input: HTMLInputElement | undefined;

  const open = async (file: File) => {
    const capture = await ResultAsync.fromPromise(
      file.text(),
      () => 'The file could not be read.'
    ).andThen(parseCapture);
    if (capture.isErr()) {
      setFailure(capture.error);
      return;
    }
    shell.setClient(createFileClient(capture.value), file.name);
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col overflow-auto p-3 text-xs">
      <div
        class="relative flex min-h-32 flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-edge p-4 text-center"
        use:fileDrop={{
          multiple: false,
          onDragStart: (valid) => setDragging(valid),
          onDragEnd: () => setDragging(false),
          onDrop: ([file]) => {
            setDragging(false);
            if (file) fireAndForget(open(file), 'devtools');
          },
        }}
      >
        <Show when={dragging()}>
          <FileDropOverlay>Drop the capture file</FileDropOverlay>
        </Show>
        <p class="text-ink-muted">
          Drop a capture file here to replay it. Every tab then shows what the
          file saved.
        </p>
        <input
          ref={input}
          type="file"
          class="hidden"
          accept=".json,application/json"
          aria-label="Capture file"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            // Cleared so choosing the same file again still reports it.
            event.currentTarget.value = '';
            if (file) fireAndForget(open(file), 'devtools');
          }}
        />
        <Button variant="secondary" size="xs" onClick={() => input?.click()}>
          Choose a file
        </Button>
        <Show when={failure()}>
          {(message) => (
            <p role="alert" class="text-failure">
              {message()}
            </p>
          )}
        </Show>
      </div>
    </div>
  );
}

/** The open capture's recording and events, or only its events when it has no recording. */
function CaptureReplay(props: { client: DevtoolsClient }) {
  const [recording, setRecording] = createSignal<
    eventWithTime[] | 'loading' | 'none'
  >('loading');

  const load = async () => {
    const read = await ResultAsync.fromPromise(
      props.client.snapshot(REPLAY_SOURCE),
      (error) => error
    );
    const parsed = replaySnapshotSchema.safeParse(read.unwrapOr(null));
    const enough = parsed.success && parsed.data.rrweb.length >= STILL_EVENTS;
    setRecording(enough ? parsed.data.rrweb : 'none');
  };
  fireAndForget(load(), 'devtools');

  const playable = () => {
    const shown = recording();
    return typeof shown === 'string' ? undefined : shown;
  };

  return (
    <Switch>
      <Match when={recording() === 'loading'}>
        <Skeleton.Root label="Loading the recording">
          <Skeleton.Text lines={4} class="p-3" />
        </Skeleton.Root>
      </Match>
      <Match when={playable()}>
        {(events) => <Recording client={props.client} events={events()} />}
      </Match>
      <Match when={recording() === 'none'}>
        <div class="flex min-h-0 flex-1 flex-col text-xs">
          <p class="shrink-0 border-b border-edge-muted p-2 text-ink-muted">
            This capture has no recording. These are its events.
          </p>
          <EventTable
            client={props.client}
            source={REPLAY_SOURCE}
            columns={TIMELINE_COLUMNS}
          />
        </div>
      </Match>
    </Switch>
  );
}

/**
 * Opens a capture file, and replays the one that is open. On the live client
 * it is a file picker. On a capture file's client it is the recording beside
 * the events of every source.
 */
export default function ReplayTab(props: { client: DevtoolsClient }) {
  return (
    <Show when={props.client.kind === 'file'} fallback={<CapturePicker />}>
      <CaptureReplay client={props.client} />
    </Show>
  );
}
