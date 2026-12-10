import { CAPTURE_SOURCE, captureSnapshotSchema } from '../../core/capture';
import type { QuickSource } from '../registry';

/**
 * Record: starts and stops the session recording. It shows on its own while
 * the page records, so the pill always says that it does.
 */
export default {
  source: CAPTURE_SOURCE,
  order: 20,
  controls(snapshot) {
    const parsed = captureSnapshotSchema.safeParse(snapshot);
    if (!parsed.success) return [];
    const { recording } = parsed.data;

    return [
      {
        id: 'recording',
        label: 'Record',
        on: recording,
        action: 'setRecording',
        args: !recording,
        default: true,
        always: recording,
      },
    ];
  },
} satisfies QuickSource;
