/**
 * Once a teammate runs on the package after a move to the thin template, it
 * tells its owner in one direct message what the move left out, and wakes
 * itself once to hear the same. Both happen once per move; a failure is
 * logged and tried again at the next start.
 */
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { fill } from '../../prompt/fill.ts';
import detailsText from './details.md' with { type: 'text' };
import droppedText from './dropped.md' with { type: 'text' };
import ownerText from './owner.md' with { type: 'text' };
import {
  type MovedRecord,
  migrationOwner,
  movedFile,
  noticedFile,
} from './record.ts';
import unloadableText from './unloadable.md' with { type: 'text' };
import wakeText from './wake.md' with { type: 'text' };

/** The one-off schedule that wakes the agent to hear about its move. */
export const movedWake = 'moved';
const logStream = 'migration';

const movedRecord: z.ZodType<MovedRecord> = z.object({
  from: z.string().regex(/^[0-9a-f]{40,64}$/),
  version: z.string(),
  dropped: z.array(z.string()),
  unloadable: z.array(z.string()),
});

const parsedJson = (text: string): unknown => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

const listed = (items: readonly string[]): string => items.join(', ');

/** The one line its owner is sent. */
export const ownerNotice = (record: MovedRecord): string =>
  fill(ownerText, {
    version: record.version,
    dropped:
      record.dropped.length === 0
        ? ''
        : fill(droppedText, {
            files: listed(record.dropped),
            commit: record.from,
          }),
    unloadable:
      record.unloadable.length === 0
        ? ''
        : fill(unloadableText, {
            capabilities: listed(record.unloadable),
            commit: record.from,
          }),
  });

/** What the agent is woken with. */
export const wakeNotice = (record: MovedRecord): string => {
  const items = [
    ...record.dropped.map((path) => `- ${path}: your edit, dropped`),
    ...record.unloadable.map(
      (path) => `- ${path}: your capability, which would not load as it was`
    ),
  ];
  return fill(wakeText, {
    version: record.version,
    details:
      items.length === 0
        ? ''
        : fill(detailsText, { items: items.join('\n'), commit: record.from }),
  });
};

export type Needs = Pick<Base, 'join'> & {
  readonly state: Pick<Base['state'], 'memory'>;
  readonly disk: Pick<Base['disk'], 'read' | 'write'>;
  readonly authority: Pick<Base['authority'], 'owner'>;
  readonly clock: Pick<Base['clock'], 'now'>;
  readonly log: Pick<Base['log'], 'event'>;
  /** Sends a direct message to a user, as the agent. */
  readonly tell: (to: string, text: string) => Promise<void>;
};

/** Tells the owner and schedules the agent's wake, once per move. */
export const announceMove = async (
  context: Needs,
  schedules: Pick<Schedules, 'set'>
): Promise<void> => {
  const directory = context.state.memory(migrationOwner);
  const text = await context.disk.read(context.join(directory, movedFile));
  if (text === undefined) return;
  const parsed = movedRecord.safeParse(parsedJson(text));
  if (!parsed.success) {
    await context.log.event(logStream, {
      op: 'announce',
      outcome: 'unreadable record',
    });
    return;
  }
  const record = parsed.data;
  const noticed = context.join(directory, noticedFile);
  if ((await context.disk.read(noticed))?.trim() === record.from) return;
  try {
    // The wake first: setting it again is harmless, sending again isn't.
    const set = await schedules.set(movedWake, {
      at: isoText(context.clock.now()),
      why: 'The agent hears what its move to @macro-inc/teammate left out.',
      data: { wake: wakeNotice(record) },
    });
    if (set.kind === 'invalid') throw new Error(set.error);
    await context.tell(context.authority.owner(), ownerNotice(record));
  } catch (error) {
    await context.log.event(logStream, {
      op: 'announce',
      outcome: 'failed',
      error: error instanceof Error ? error.name : 'unknown',
    });
    return;
  }
  try {
    await context.disk.write(noticed, `${record.from}\n`);
  } catch (error) {
    // The start goes on; the owner may hear it again on the next one.
    await context.log.event(logStream, {
      op: 'announce',
      outcome: 'marker failed',
      error: error instanceof Error ? error.name : 'unknown',
    });
  }
};
