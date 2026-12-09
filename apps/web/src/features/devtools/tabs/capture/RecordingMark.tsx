import type { DevtoolsClient } from '@app/lib/devtools';
import { Show } from 'solid-js';
import { createCaptureSnapshot } from './capture-snapshot';

/**
 * The red dot that means recording, as the app's call and timer dots draw
 * it. Hidden from assistive technology: put the words beside it.
 */
export function RecordingDot(props: { 'data-testid'?: string }) {
  return (
    <span
      aria-hidden="true"
      data-testid={props['data-testid']}
      class="size-1.5 shrink-0 rounded-full bg-failure"
    />
  );
}

/**
 * The dot beside the Capture tab's title while the page is recorded. It is
 * in the tab strip, so it shows whichever tab is open. The tab's name stays
 * `Capture`: the Capture tab says in words that it records.
 */
export function RecordingMark(props: { client: DevtoolsClient }) {
  const { snapshot } = createCaptureSnapshot(props.client);
  const recording = () => {
    const shown = snapshot();
    return typeof shown !== 'string' && shown.recording;
  };

  return (
    <Show when={recording()}>
      <RecordingDot data-testid="capture-recording-mark" />
    </Show>
  );
}
