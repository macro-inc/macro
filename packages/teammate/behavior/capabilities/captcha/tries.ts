/**
 * How often the solver has had a go at one page's check lately: its own
 * tries are bounded (`mostTries` in a `triesWindow`), each after a reload
 * for a fresh check, and an owner's explicit "try again" starts the count
 * over. Kept on disk, so every script's process sees the same count.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Disk } from '../../context/disk.ts';

/** Most solves of one page's check in a window, before it goes to a person. */
export const mostTries = 3;
/** The window tries are counted in. */
export const triesWindow = Temporal.Duration.from({ minutes: 30 });

const Ledger = z.record(z.string(), z.array(z.string()));

export type Tries = {
  /** Solves of this page's check started in the window. Throws when the ledger can't be read. */
  readonly count: (page: string) => Promise<number>;
  readonly record: (page: string) => Promise<void>;
  /** Forgets this page's tries and records this one: the owner asked again. */
  readonly restart: (page: string) => Promise<void>;
  /** Forgets this page's tries: it was cleared. */
  readonly clear: (page: string) => Promise<void>;
};

/**
 * The page a check belongs to: its origin and path, never its query. A URL
 * with no origin of its own (`about:`, `data:`) or none at all is its own page.
 */
export const pageOf = (url: string): string => {
  if (!URL.canParse(url)) return url;
  const parsed = new URL(url);
  return parsed.origin === 'null'
    ? `${parsed.protocol}${parsed.pathname}`
    : `${parsed.origin}${parsed.pathname}`;
};

/** A time the ledger holds, or undefined for one that isn't a time. */
const instant = (text: string): Temporal.Instant | undefined => {
  try {
    return Temporal.Instant.from(text);
  } catch {
    return undefined;
  }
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
  /** The ledger with every try older than the window (or not a time) dropped. */
  const recent = async (): Promise<Record<string, string[]>> => {
    const text = await disk.read(file);
    if (text === undefined || text.trim() === '') return {};
    const ledger = Ledger.parse(JSON.parse(text));
    const since = clock.now().subtract(triesWindow);
    return Object.fromEntries(
      Object.entries(ledger).flatMap(([page, times]) => {
        const kept = times.filter((time) => {
          const at = instant(time);
          return at !== undefined && Temporal.Instant.compare(at, since) > 0;
        });
        return kept.length === 0 ? [] : [[page, kept]];
      })
    );
  };
  /** The ledger, or none when it can't be read: a write starts it over. */
  const writable = () => recent().catch(() => ({}));
  const write = (ledger: Record<string, string[]>) =>
    disk.write(file, `${JSON.stringify(ledger)}\n`);
  return {
    count: async (page) => (await recent())[page]?.length ?? 0,
    record: async (page) => {
      const ledger: Record<string, string[]> = await writable();
      ledger[page] = [...(ledger[page] ?? []), isoText(clock.now())];
      await write(ledger);
    },
    restart: async (page) => {
      const ledger: Record<string, string[]> = await writable();
      ledger[page] = [isoText(clock.now())];
      await write(ledger);
    },
    clear: async (page) => {
      const ledger: Record<string, string[]> = await writable();
      delete ledger[page];
      await write(ledger);
    },
  };
};
