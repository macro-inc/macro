import { z } from 'zod';

export const CAPTURE_SOURCE = 'capture';

/** The `capture` source's snapshot. The tab parses it: it can come from a capture file. */
export const captureSnapshotSchema = z.object({
  /** True once the user has turned recording on. It starts off. */
  recording: z.boolean(),
  /** The time the buffered rrweb events span. */
  seconds: z.number(),
  events: z.number(),
  /** The size of the buffered rrweb events as JSON text. */
  bytes: z.number(),
});

/**
 * The argument of the `export` action. `recording` saves the whole buffer,
 * `snapshot` only the newest full snapshot: a still frame.
 */
export const captureExportSchema = z.object({
  mode: z.enum(['recording', 'snapshot']),
});

export type CaptureMode = z.infer<typeof captureExportSchema>['mode'];
