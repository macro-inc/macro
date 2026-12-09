/**
 * Telling the owner what the agent decided on its own. A migration that
 * doesn't ask its owner (`ask_owner: false`), applied or declined by the
 * agent itself (no `decidedBy`), is DMed to the owner by the runtime, not
 * left to the model: the owner message for one that changed the brain, the
 * reason for one declined.
 *
 * Answers go into an outbox file under the agent's run state, never
 * committed, so one made in any process reaches the owner: the agent's own
 * (a capability script) or a `bin/agent applyMigration` its shell ran,
 * which exits before any DM could go. The agent's process sends what the
 * outbox holds as one DM when the migrations wake that made them ends
 * (`during`), at each migrations check (at start and daily), and a short
 * while after the last answer it made itself (`limits.tellAfter`). A DM
 * that fails stays in the outbox for the next send.
 */
import { appendFile, mkdir, readFile, rename, rm } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { Trace } from '../../agent/trace.ts';
import { folderOf, type Status } from './manifest.ts';

/** One answer the owner hears about. */
export type Told = {
  readonly number: number;
  readonly title: string;
  readonly status: Extract<Status, 'applied' | 'adapted' | 'declined'>;
  /** The owner message, or for a decline, its reason. */
  readonly text: string;
};

export type OwnerTelling = {
  /** Adds an answer to the next DM, in the outbox. */
  readonly add: (told: Told) => Promise<void>;
  /** Runs `work` (a wake), sending what it answered as one DM when it ends. */
  readonly during: <Value>(work: () => Promise<Value>) => Promise<Value>;
  /** Sends what the outbox holds now. */
  readonly flush: () => Promise<void>;
};

const paragraph = ({ number, title, status, text }: Told): string =>
  status === 'declined'
    ? `Migration ${folderOf(number)}, "${title}": I declined it. ${text.trim()}`
    : `Migration ${folderOf(number)}, "${title}": ${text.trim()}`;

/** The one DM for a batch of answers. */
export const toldText = (batch: readonly Told[]): string =>
  [
    `I answered ${batch.length === 1 ? 'a change' : 'changes'} Macro suggested for my own repository, without asking you first:`,
    ...batch.map(paragraph),
  ].join('\n\n');

export const ownerTelling = ({
  outbox,
  dm,
  trace,
  failed,
  afterMs,
}: {
  /** The outbox file: one answer per line, shared by every process of the agent. */
  readonly outbox: string;
  readonly dm: (text: string) => Promise<void>;
  readonly trace: Trace;
  /** Records a DM that couldn't be sent; never throws. */
  readonly failed: (error: unknown) => Promise<void>;
  /** How long after the last answer outside a wake the DM goes. */
  readonly afterMs: number;
}): OwnerTelling => {
  /** What is being sent: the outbox's lines are moved here first, so an answer added meanwhile waits for the next send. */
  const sending = `${outbox}.sending`;
  let holding = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let flushing = Promise.resolve();

  const take = async (): Promise<void> => {
    const moved = `${outbox}.${Bun.randomUUIDv7()}`;
    try {
      await rename(outbox, moved);
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return;
      throw error;
    }
    await appendFile(sending, await readFile(moved));
    await rm(moved);
  };

  const pending = async (): Promise<readonly Told[]> => {
    const text = await readFile(sending, 'utf8').catch((error) => {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return '';
      throw error;
    });
    return text
      .split('\n')
      .flatMap((line): readonly Told[] => {
        // A line cut short by a process that stopped mid-write is dropped.
        try {
          return line.trim() === '' ? [] : [JSON.parse(line) as Told];
        } catch {
          return [];
        }
      });
  };

  const send = async (): Promise<void> => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    try {
      await take();
      const batch = await pending();
      if (batch.length === 0) return;
      await trace('agent.migration.tell_owner', async (span) => {
        span.set('agent.migration.told', batch.length);
        span.set(
          'agent.migration.numbers',
          batch.map(({ number }) => number).join(',')
        );
        await dm(toldText(batch));
      });
      await rm(sending, { force: true });
    } catch (error) {
      await failed(error);
    }
  };

  // One send at a time in this process.
  const flush = (): Promise<void> => {
    flushing = flushing.then(send);
    return flushing;
  };

  return {
    add: async (told) => {
      await mkdir(dirname(outbox), { recursive: true });
      await appendFile(outbox, `${JSON.stringify(told)}\n`);
      if (holding > 0) return;
      if (timer !== undefined) clearTimeout(timer);
      timer = setTimeout(() => void flush(), afterMs);
      timer.unref?.();
    },
    during: async (work) => {
      holding++;
      try {
        return await work();
      } finally {
        holding--;
        if (holding === 0) await flush();
      }
    },
    flush,
  };
};
