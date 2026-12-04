/**
 * Telling the owner what the agent decided on its own. A migration that
 * doesn't ask its owner (`ask_owner: false`), applied or declined by the
 * agent itself (no `decidedBy`), is DMed to the owner by the runtime, not
 * left to the model: the owner message for one that changed the brain, the
 * reason for one declined.
 *
 * Answers are gathered and sent as one DM: when the migrations wake that
 * made them ends (`during`), or, for one answered in another wake, a short
 * while after the last one (`limits.tellAfter`). They are held in memory
 * only: a process that stops before the DM goes doesn't send it.
 */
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
  /** Adds an answer to the next DM. */
  readonly add: (told: Told) => void;
  /** Runs `work` (a wake), sending what it answered as one DM when it ends. */
  readonly during: <Value>(work: () => Promise<Value>) => Promise<Value>;
  /** Sends what is gathered now. */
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
  dm,
  trace,
  failed,
  afterMs,
}: {
  readonly dm: (text: string) => Promise<void>;
  readonly trace: Trace;
  /** Records a DM that couldn't be sent; never throws. */
  readonly failed: (error: unknown) => Promise<void>;
  /** How long after the last answer outside a wake the DM goes. */
  readonly afterMs: number;
}): OwnerTelling => {
  let gathered: Told[] = [];
  let holding = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const flush = async (): Promise<void> => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
    if (gathered.length === 0) return;
    const batch = gathered;
    gathered = [];
    try {
      await trace('agent.migration.tell_owner', async (span) => {
        span.set('agent.migration.told', batch.length);
        span.set(
          'agent.migration.numbers',
          batch.map(({ number }) => number).join(',')
        );
        await dm(toldText(batch));
      });
    } catch (error) {
      await failed(error);
    }
  };

  return {
    add: (told) => {
      gathered.push(told);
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
