/**
 * A person taking control of the agent's screen, and handing it back, as
 * events the agent reacts to while it keeps running. The harness writes two
 * files in the agent's home before a take-over counts: the advisory
 * (`state/screen-driver`, `human:<driveId>:<takenAtMs>`), which every
 * desktop and browser step checks, and the drive's record
 * (`state/screen-drive.json`: who, when, and on hand-back the note), kept
 * until the next drive. Events are worked out from those files against the
 * last one the agent finished handling, so a restart in the middle of a drive
 * delivers what it missed, once per drive and phase.
 */
import { z } from 'zod';

export const DriveRecord = z.object({
  driveId: z.string(),
  driver: z.object({ name: z.string().nullable() }),
  takenAt: z.string(),
  returnedAt: z.string().optional(),
  note: z.string().optional(),
});
export type DriveRecord = z.infer<typeof DriveRecord>;

/** The last event every handler finished: its drive and phase. */
export const Ack = z.object({
  driveId: z.string(),
  phase: z.enum(['taken', 'returned']),
});
export type Ack = z.infer<typeof Ack>;

export type Driver = { readonly name: string | null };

export type ControlEvent =
  | {
      readonly kind: 'controlTaken';
      readonly driveId: string;
      readonly driver: Driver;
      /** When they took it, ISO 8601. */
      readonly at: string;
    }
  | {
      readonly kind: 'controlReturned';
      readonly driveId: string;
      readonly driver: Driver;
      /** What they wrote when they handed it back. */
      readonly note?: string;
      /** When they took it, ISO 8601, when the drive's record says. */
      readonly takenAt?: string;
      /** When they handed it back, ISO 8601. */
      readonly at: string;
    };

/** What the files say now. */
export type Observed = {
  /** The advisory's contents, or undefined when nobody drives. */
  readonly advisory: string | undefined;
  /** The drive's record, if one parsed. */
  readonly drive: DriveRecord | undefined;
  /** Now, ISO 8601: the time of an event whose record says none. */
  readonly now: string;
};

/**
 * Whether a person drives and which drive, from the advisory
 * (`human:<driveId>:<takenAtMs>`). One without a drive id names no drive
 * the agent could react to.
 */
export const advisedDrive = (
  advisory: string | undefined
):
  | { readonly driving: false }
  | { readonly driving: true; readonly driveId: string | undefined } => {
  const text = advisory?.trim();
  if (text === undefined || !/^human(?::|$)/.test(text))
    return { driving: false };
  const driveId = text.split(':')[1];
  return {
    driving: true,
    driveId: driveId === undefined || driveId === '' ? undefined : driveId,
  };
};

const recordOf = (observed: Observed, driveId: string) =>
  observed.drive?.driveId === driveId ? observed.drive : undefined;

const taken = (observed: Observed, driveId: string): ControlEvent => {
  const record = recordOf(observed, driveId);
  return {
    kind: 'controlTaken',
    driveId,
    driver: { name: record?.driver.name ?? null },
    at: record?.takenAt ?? observed.now,
  };
};

const returned = (observed: Observed, driveId: string): ControlEvent => {
  const record = recordOf(observed, driveId);
  return {
    kind: 'controlReturned',
    driveId,
    driver: { name: record?.driver.name ?? null },
    ...(record?.note === undefined ? {} : { note: record.note }),
    ...(record === undefined ? {} : { takenAt: record.takenAt }),
    at: record?.returnedAt ?? observed.now,
  };
};

/**
 * The next event to deliver, or undefined when the agent is up to date. A
 * drive that ended unseen (a newer one already started) is handed back
 * first, so every `controlTaken` is followed by its `controlReturned`. If
 * `controlTaken` was missed (for example across a restart or a sub-second
 * take-and-return race), a finished drive record (`observed.drive.returnedAt`)
 * for an unacknowledged drive still emits `controlReturned` once.
 */
export const nextEvent = (
  observed: Observed,
  ack: Ack | undefined
): ControlEvent | undefined => {
  const advised = advisedDrive(observed.advisory);
  if (!advised.driving) {
    if (ack?.phase === 'taken') return returned(observed, ack.driveId);
    if (
      observed.drive?.returnedAt !== undefined &&
      ack?.driveId !== observed.drive.driveId
    )
      return returned(observed, observed.drive.driveId);
    return undefined;
  }
  const driveId = advised.driveId;
  if (driveId === undefined) return undefined;
  if (ack?.driveId === driveId) return undefined;
  if (ack?.phase === 'taken') return returned(observed, ack.driveId);
  return taken(observed, driveId);
};

/** What an event leaves acknowledged once every handler finished it. */
export const ackOf = (event: ControlEvent): Ack => ({
  driveId: event.driveId,
  phase: event.kind === 'controlTaken' ? 'taken' : 'returned',
});
