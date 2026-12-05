/** The listening area's shapes, as they cross a process or go to disk. */
import { z } from 'zod';

export const StartSchema = z.object({
  purpose: z.string(),
  listenFor: z.string().optional(),
  until: z.string().optional(),
});

/** What `startListening` takes. */
export type Start = {
  /** Why you are listening, in a sentence: the sounds model and your wakes read it. */
  readonly purpose: string;
  /** What should wake you when it is heard, in words ("a frog croaking", "someone says the build is done"). */
  readonly listenFor?: string;
  /** An ISO instant to stop at, if sooner than the 10-minute limit. */
  readonly until?: string;
};

export const NowSchema = z.object({
  id: z.string(),
  purpose: z.string(),
  listenFor: z.string().optional(),
  since: z.string(),
  endsAt: z.string(),
});

/** The session listening now: what the indicator shows. */
export type Now = z.infer<typeof NowSchema>;

export const endReasons = ['asked', 'limit', 'until', 'failed'] as const;
export type EndReason = (typeof endReasons)[number];

export const ResultSchema = z.object({
  id: z.string(),
  purpose: z.string(),
  since: z.string(),
  ended: z.string(),
  endedBecause: z.enum(endReasons),
  transcript: z.array(z.object({ at: z.number(), text: z.string() })),
  /** Whether speech was transcribed throughout: `failed` when the speech gateway broke, so `transcript` may miss speech. */
  transcription: z.enum(['ok', 'failed']),
  sounds: z.array(z.object({ at: z.number(), sound: z.string() })),
  music: z.array(z.object({ at: z.number(), music: z.string() })),
  heard: z.array(z.object({ at: z.number(), what: z.string() })),
  recording: z.string(),
  wakes: z.number(),
});

/**
 * A finished session. Times (`at`) are seconds from its start. `recording`
 * is the path of its WAV on this computer, to attach where it's wanted.
 */
export type Result = z.infer<typeof ResultSchema>;
