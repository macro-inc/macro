import { z } from 'zod';
import type { CaptureFile } from '../../../../src/features/devtools/capture/capture-file';
import { createRecorder } from '../../../../src/features/devtools/capture/recorder';
import {
  CAPTURE_SOURCE,
  captureExportSchema,
} from '../../../../src/features/devtools/core/capture';
import type { DevtoolsFixture } from '../fake-client';

/** A spec makes the page private by setting this hash. */
const PRIVATE_HASH = '#private-call';

// The app's own recorder, recording this page.
const recorder = createRecorder({
  isPrivatePage: () => window.location.hash === PRIVATE_HASH,
});
// Undefined until the Capture tab first asks: rrweb then stays out of the
// other tabs' specs.
let recording: boolean | undefined;

function record(on: boolean) {
  recording = on;
  if (on) recorder.start();
  else recorder.stop();
}

/** The `capture` source as `install/capture.ts` registers it, with no other sources to save. */
export default {
  id: CAPTURE_SOURCE,
  title: 'Capture',
  get snapshot() {
    if (recording === undefined) record(true);
    return { recording: recording === true, ...recorder.stats() };
  },
  actions: {
    setRecording(args) {
      record(z.boolean().parse(args));
      return null;
    },
    export(args) {
      const { mode } = captureExportSchema.parse(args);
      return {
        version: 1,
        createdAt: new Date().toISOString(),
        app: { build: 'dev', mode: 'test', platform: 'web', url: '' },
        sources: [],
        rrweb: recorder.events(mode),
      } satisfies CaptureFile;
    },
  },
} satisfies DevtoolsFixture;
