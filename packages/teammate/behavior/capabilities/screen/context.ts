/**
 * The take-over area's ports: reading the harness's files, and the area's
 * own record of what it handled and of work a take-over interrupted. Made once
 * per context: the agent's process is their one writer.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { jsonLine } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { type ScreenConfig, screenConfig } from './config.ts';
import { Ack, DriveRecord, type Observed } from './control.ts';

export type ScreenPorts = {
  readonly config: ScreenConfig;
  /** What the harness's files say now. */
  readonly observe: () => Promise<Observed>;
  readonly acked: () => Promise<Ack | undefined>;
  readonly ack: (ack: Ack) => Promise<void>;
  /** A desktop or browser step was refused in `driveId`: resume on hand-back. */
  readonly interrupt: (driveId: string) => Promise<void>;
  /** Whether a step was refused in `driveId`. */
  readonly interrupted: (driveId: string) => Promise<boolean>;
  /** The agent asked a person to take over its screen (a human check it couldn't clear). */
  readonly ask: () => Promise<void>;
  /**
   * Whether the agent had asked for the take-over that began at `takenAt`:
   * it asked before then, within two hours.
   */
  readonly askedBefore: (takenAt: string) => Promise<boolean>;
  /** Forgets the ask, once a hand-back answered it. */
  readonly answered: () => Promise<void>;
};

/** A file's JSON as `schema`, or undefined when it's missing or isn't that. */
const parsed = <Value>(
  schema: z.ZodType<Value>,
  text: string | undefined
): Value | undefined => {
  if (text === undefined) return undefined;
  try {
    const result = schema.safeParse(JSON.parse(text));
    return result.success ? result.data : undefined;
  } catch {
    return undefined;
  }
};

const Interrupted = z.object({ driveId: z.string() });
const Asked = z.object({ at: z.string() });

/**
 * How long an ask for a take-over stands: long enough for an owner to see
 * it and take over, short enough that an ask nobody answered doesn't label
 * an unrelated drive later.
 */
const askStands = Temporal.Duration.from({ hours: 2 });

/** Whether an ask at `asked` led to a take-over at `takenAt`. */
export const askLed = (asked: string, takenAt: string): boolean => {
  try {
    const at = Temporal.Instant.from(asked);
    const taken = Temporal.Instant.from(takenAt);
    return (
      Temporal.Instant.compare(at, taken) <= 0 &&
      Temporal.Instant.compare(at.add(askStands), taken) >= 0
    );
  } catch {
    return false;
  }
};

const makePorts = (base: Base): ScreenPorts => {
  const config = screenConfig(base);
  const { disk } = base;
  return {
    config,
    observe: async () => ({
      advisory: await disk.read(config.advisory),
      drive: parsed(DriveRecord, await disk.read(config.drive)),
      now: isoText(base.clock.now()),
    }),
    acked: async () => parsed(Ack, await disk.read(config.acked)),
    ack: (ack) => disk.write(config.acked, jsonLine(ack)),
    interrupt: async (driveId) => {
      const known = parsed(Interrupted, await disk.read(config.interrupted));
      if (known?.driveId !== driveId)
        await disk.write(config.interrupted, jsonLine({ driveId }));
    },
    interrupted: async (driveId) =>
      parsed(Interrupted, await disk.read(config.interrupted))?.driveId ===
      driveId,
    ask: () =>
      disk.write(config.asked, jsonLine({ at: isoText(base.clock.now()) })),
    askedBefore: async (takenAt) => {
      const asked = parsed(Asked, await disk.read(config.asked));
      return asked !== undefined && askLed(asked.at, takenAt);
    },
    answered: () => disk.remove(config.asked),
  };
};

const made = new WeakMap<Base, ScreenPorts>();

export const screenPorts = (base: Base): ScreenPorts => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makePorts(base);
  made.set(base, ports);
  return ports;
};

/** What the take-over area adds to the agent's context. */
export const screenContext = (base: Base) =>
  behavior<Base>().decorate({ screen: screenPorts(base) });

export type ScreenContext = ContextOf<ReturnType<typeof screenContext>>;
