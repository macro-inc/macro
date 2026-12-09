import { isPrivateCallPage } from '@app/lib/analytics/analytics';
import { createLocalClient, registerDevtoolsSource } from '@app/lib/devtools';
import { z } from 'zod';
import { buildCapture } from '../capture/capture-file';
import { createOptInRecording, createRecorder } from '../capture/recorder';
import { CAPTURE_SOURCE, captureExportSchema } from '../core/capture';

/**
 * The `capture` source: records the session once the user has turned
 * recording on, and builds the capture file.
 */
export default function install(): () => void {
  const recorder = createRecorder({ isPrivatePage: isPrivateCallPage });
  const recording = createOptInRecording(recorder, () => localStorage);

  const unregister = registerDevtoolsSource({
    id: CAPTURE_SOURCE,
    title: 'Capture',
    snapshot: () => ({ recording: recording.on(), ...recorder.stats() }),
    actions: {
      setRecording(args) {
        recording.set(z.boolean().parse(args));
        return null;
      },
      async export(args) {
        const { mode } = captureExportSchema.parse(args);
        return await buildCapture(createLocalClient(), recorder.events(mode));
      },
    },
  });

  return () => {
    recorder.stop();
    unregister();
  };
}
