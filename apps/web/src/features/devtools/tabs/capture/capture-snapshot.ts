import type { DevtoolsClient } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { createSignal, onCleanup } from 'solid-js';
import type { z } from 'zod';
import { CAPTURE_SOURCE, captureSnapshotSchema } from '../../core/capture';

const REFRESH_MS = 1000;

type CaptureSnapshot = z.infer<typeof captureSnapshotSchema>;

/**
 * The client's capture snapshot, read again every second: the buffer grows
 * while the page records, and the Capture tab's switch changes what the tab
 * strip's dot must show. A capture file's snapshot does not change, so it is
 * read once.
 *
 * `unavailable`: the client has no capture snapshot that parses.
 */
export function createCaptureSnapshot(client: DevtoolsClient) {
  const [snapshot, setSnapshot] = createSignal<
    CaptureSnapshot | 'loading' | 'unavailable'
  >('loading');

  const reload = async () => {
    const read = await ResultAsync.fromPromise(
      client.snapshot(CAPTURE_SOURCE),
      (error) => error
    );
    const parsed = captureSnapshotSchema.safeParse(read.unwrapOr(null));
    setSnapshot(parsed.success ? parsed.data : 'unavailable');
  };
  fireAndForget(reload(), 'devtools');
  if (client.kind !== 'file') {
    const timer = setInterval(
      () => fireAndForget(reload(), 'devtools'),
      REFRESH_MS
    );
    onCleanup(() => clearInterval(timer));
  }

  return { snapshot, reload };
}
