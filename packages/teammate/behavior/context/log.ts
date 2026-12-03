import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { maskSecretsInJson } from '../redaction/index.ts';
import { type Disk, jsonLine } from './disk.ts';

/** The log a failure goes to: a handler's, a wake's, a diagnosis's, the ring's. */
export const failuresLog = 'failures';

/** An error's class for a log line or a span: its name, or its type when it isn't an `Error`; never its message, which could quote a request or a value. */
export const errorClass = (error: unknown): string =>
  error instanceof Error ? error.name : typeof error;

/**
 * Logs you can read back: JSONL with an instant on every line, one file per
 * stream, and one index with a line per run. Secrets in an entry's text are
 * masked (`redaction`) before it is written.
 */
export type Log = {
  /** Appends `entry`, with the time, to the stream's file. Never throws. */
  readonly event: (stream: string, entry: object) => Promise<void>;
  /** The stream's file, for whoever reads it back. */
  readonly file: (stream: string) => string;
};

export const log = ({
  directory,
  join,
  disk,
  clock,
}: {
  readonly directory: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly disk: Pick<Disk, 'append'>;
  readonly clock: Pick<Clock, 'now'>;
}): Log => {
  const file = (stream: string) => join(directory, `${stream}.jsonl`);
  return {
    file,
    event: (stream, entry) => {
      // A line that held secrets says how many were masked, never which.
      const masked = maskSecretsInJson(entry);
      const line = {
        at: isoText(clock.now()),
        ...(typeof masked.value === 'object' ? masked.value : {}),
        ...(masked.count === 0 ? {} : { secrets_masked: masked.count }),
      };
      return disk.append(file(stream), jsonLine(line)).catch(() => undefined);
    },
  };
};
