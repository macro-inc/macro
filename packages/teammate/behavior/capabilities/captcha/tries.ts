/**
 * How often the solver has had a go at one page's check lately: its own
 * tries are bounded (`mostTries` in a `triesWindow`), each after a reload
 * for a fresh check, and an owner's explicit "try again" clears the count.
 * Kept on disk, so every script's process sees the same count.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';

/** Most solves of one page's check in a window, before it goes to a person. */
export const mostTries = 3;
/** The window tries are counted in. */
export const triesWindow = Temporal.Duration.from({ minutes: 30 });

const Ledger = z.record(z.string(), z.array(z.string()));

export type Tries = {
  /** Solves of this page's check started in the window. */
  readonly count: (page: string) => Promise<number>;
  readonly record: (page: string) => Promise<void>;
  /** Forgets this page's tries: it was cleared, or the owner asked again. */
  readonly clear: (page: string) => Promise<void>;
};

/** The page a check belongs to: its origin and path, never its query. */
export const pageOf = (url: string): string => {
  const parsed = new URL(url);
  return `${parsed.origin}${parsed.pathname}`;
};

export const fileTries = ({
  disk,
  file,
  clock,
}: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  readonly file: string;
  readonly clock: Pick<Clock, 'now'>;
}): Tries => {
  /** The ledger with every try older than the window dropped. */
  const recent = async (): Promise<Record<string, string[]>> => {
    const since = clock.now().subtract(triesWindow);
    const ledger =
      (await readJson(disk, file, Ledger).catch(() => undefined)) ?? {};
    return Object.fromEntries(
      Object.entries(ledger).flatMap(([page, times]) => {
        const kept = times.filter(
          (time) =>
            Temporal.Instant.compare(Temporal.Instant.from(time), since) > 0
        );
        return kept.length === 0 ? [] : [[page, kept]];
      })
    );
  };
  return {
    count: async (page) => (await recent())[page]?.length ?? 0,
    record: async (page) => {
      const ledger = await recent();
      ledger[page] = [...(ledger[page] ?? []), isoText(clock.now())];
      await writeJson(disk, file, ledger);
    },
    clear: async (page) => {
      const ledger = await recent();
      delete ledger[page];
      await writeJson(disk, file, ledger);
    },
  };
};
