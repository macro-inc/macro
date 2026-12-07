/**
 * Boot: the process's own lifecycle as a source. `started` fires once per
 * boot, saying why the process is up (first boot, a clean restart, a crash,
 * an update or a move to another host), what versions it runs and ran
 * before, and how long it was down. Handlers use it to resume or report work
 * a restart cut off, say what was updated, or introduce a new agent.
 *
 * It keeps two small files: a boot record, written when `started` is first
 * read and refreshed while the process lives (so a crash's downtime can be
 * measured), and a clean-stop marker, written by `stopping()` on an orderly
 * shutdown. Both belong in state that is never committed: they describe this
 * computer's process, not the agent.
 *
 *     behavior().use(boot({ files, record, cleanStop, clock, versions, id }))
 *       .on((sources) => sources.started, async (started, context) => …)
 */
import { z } from 'zod';
import { behavior } from '../../core/behavior.ts';
import { source } from '../../core/event.ts';
import type { Files } from '../../core/state.ts';
import type { Clock } from '../time/index.ts';
import { instant, isoText } from '../time/index.ts';

/** What the process runs. `runtime` is required; the others when the host knows them. */
export const Versions = z.object({
  runtime: z.string(),
  package: z.string().optional(),
  image: z.string().optional(),
  /** The machine or host the process runs on, so a move can be told from a restart. */
  host: z.string().optional(),
});
export type Versions = z.infer<typeof Versions>;

export const BootRecord = z.object({
  bootId: z.string(),
  startedAt: z.string(),
  versions: Versions,
  /** Refreshed while the process lives: after a crash, the last moment it was known up. */
  lastAliveAt: z.string(),
});
export type BootRecord = z.infer<typeof BootRecord>;

export const CleanStop = z.object({
  bootId: z.string(),
  stoppedAt: z.string(),
});
export type CleanStop = z.infer<typeof CleanStop>;

/** Why the process is up. */
export type Reason =
  | 'first_boot'
  | 'restart'
  | 'crash'
  | 'update'
  | 'host_move';

export type Started = {
  /** New every boot. Work tagged with another boot's id was cut off by a restart. */
  readonly bootId: string;
  readonly reason: Reason;
  readonly startedAt: string;
  readonly versions: Versions;
  /** The boot before this one, if there was one. */
  readonly previous?: {
    readonly bootId: string;
    readonly startedAt: string;
    /** When it stopped: its clean stop, or, after a crash, when it was last known alive. */
    readonly stoppedAt: string;
    readonly clean: boolean;
    readonly versions: Versions;
  };
  /** From the previous boot's stop to this start. */
  readonly downMs?: number;
};

/**
 * Why the process is up, from what the previous boot left. A version change
 * wins over how it stopped: an update restarts the process too.
 */
export const reasonOf = (
  previous: BootRecord | undefined,
  clean: boolean,
  versions: Versions
): Reason => {
  if (previous === undefined) return 'first_boot';
  const was = previous.versions;
  if (was.runtime !== versions.runtime || was.package !== versions.package)
    return 'update';
  if (
    was.host !== undefined &&
    versions.host !== undefined &&
    was.host !== versions.host
  )
    return 'host_move';
  return clean ? 'restart' : 'crash';
};

/** The `started` event, from the previous boot's files and this boot's facts. */
export const startedOf = ({
  previous,
  cleanStop,
  bootId,
  now,
  versions,
}: {
  readonly previous: BootRecord | undefined;
  readonly cleanStop: CleanStop | undefined;
  readonly bootId: string;
  readonly now: Temporal.Instant;
  readonly versions: Versions;
}): Started => {
  const clean = previous !== undefined && cleanStop?.bootId === previous.bootId;
  const reason = reasonOf(previous, clean, versions);
  const base = { bootId, reason, startedAt: isoText(now), versions };
  if (previous === undefined) return base;
  const stoppedAt =
    clean && cleanStop !== undefined
      ? cleanStop.stoppedAt
      : previous.lastAliveAt;
  const downMs = Math.max(
    0,
    now.epochMilliseconds - instant(stoppedAt).epochMilliseconds
  );
  return {
    ...base,
    previous: {
      bootId: previous.bootId,
      startedAt: previous.startedAt,
      stoppedAt,
      clean,
      versions: previous.versions,
    },
    downMs,
  };
};

/** How often the boot record says the process is still alive. */
export const aliveEveryMs = 60_000;

/** A file's JSON parsed with `schema`, or undefined if it is missing or isn't that. */
const readJson = async <T>(
  files: Files,
  path: string,
  schema: z.ZodType<T>
): Promise<T | undefined> => {
  const text = await files.read(path);
  if (text === undefined || text.trim() === '') return undefined;
  try {
    const parsed = schema.safeParse(JSON.parse(text));
    return parsed.success ? parsed.data : undefined;
  } catch {
    // A torn or hand-edited file reads as missing: the boot is then a first boot or a crash, never a failure.
    return undefined;
  }
};

const writeJson = (files: Files, path: string, value: unknown) =>
  files.write(path, `${JSON.stringify(value, null, '\t')}\n`);

export type Boot = {
  /** This boot's id, known before `started` fires. */
  readonly bootId: string;
  /** Says the process is stopping in order, so the next boot is a restart, not a crash. Call it before exiting. */
  readonly stopping: () => Promise<void>;
};

export const boot = ({
  files,
  record,
  cleanStop,
  clock,
  versions,
  id,
  signal,
}: {
  readonly files: Files;
  /** The boot record's path. */
  readonly record: string;
  /** The clean-stop marker's path. */
  readonly cleanStop: string;
  readonly clock: Clock;
  readonly versions: Versions;
  /** A new id, e.g. `crypto.randomUUID`. */
  readonly id: () => string;
  /** Ends the source's liveness refresh, e.g. on shutdown. */
  readonly signal?: AbortSignal;
}) => {
  const bootId = id();
  const startedAt = isoText(clock.now());
  const recordNow = (): BootRecord => ({
    bootId,
    startedAt,
    versions,
    lastAliveAt: isoText(clock.now()),
  });

  async function* started(): AsyncGenerator<Started> {
    const previous = await readJson(files, record, BootRecord);
    const stopped = await readJson(files, cleanStop, CleanStop);
    await writeJson(files, record, recordNow());
    yield startedOf({
      previous,
      cleanStop: stopped,
      bootId,
      now: instant(startedAt),
      versions,
    });
    // Once handlers have had it, keep saying the process is alive, so a
    // crash's downtime is measured from when it was last up.
    const halted = (): boolean => signal?.aborted === true;
    while (!halted()) {
      await clock.sleep(aliveEveryMs);
      if (halted()) return;
      try {
        await writeJson(files, record, recordNow());
      } catch {
        // A missed refresh only makes a later crash look longer.
      }
    }
  }

  const state: Boot = {
    bootId,
    stopping: async () => {
      await writeJson(files, cleanStop, {
        bootId,
        stoppedAt: isoText(clock.now()),
      } satisfies CleanStop);
    },
  };
  // Replayable: a service restart starts a new process, which fires `started`
  // again. Without a delivery class, any behavior handling it is ineligible for
  // live runtime updates (`serve` never writes the ready receipt the updater
  // waits for).
  return behavior()
    .decorate({ boot: state })
    .source({ started: source(started(), 'replayable') });
};
