import { z } from 'zod';
import type { CaptureFile } from '../../../../src/features/devtools/capture/capture-file';
import {
  createOptInRecording,
  createRecorder,
} from '../../../../src/features/devtools/capture/recorder';
import {
  CAPTURE_SOURCE,
  captureExportSchema,
} from '../../../../src/features/devtools/core/capture';
import type { DevtoolsFixture } from '../fake-client';

/** A spec makes the page private by setting this hash. */
const PRIVATE_HASH = '#private-call';

// The app's own recorder and opt-in, over this page: nothing records, and
// rrweb stays out of every spec, until a spec turns Record on.
const recorder = createRecorder({
  isPrivatePage: () => window.location.hash === PRIVATE_HASH,
});
const recording = createOptInRecording(recorder, () => localStorage);

/** The `capture` source as `install/capture.ts` registers it, with no other sources to save. */
export default {
  id: CAPTURE_SOURCE,
  title: 'Capture',
  get snapshot() {
    return { recording: recording.on(), ...recorder.stats() };
  },
  actions: {
    setRecording(args) {
      recording.set(z.boolean().parse(args));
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
