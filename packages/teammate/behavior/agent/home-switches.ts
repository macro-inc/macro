/**
 * The teammate's Home Manager switches, as spans. A switch is the native
 * `home-manager` command (the `home-manager` guide), which reports nothing
 * itself: Macro's base configuration (`macro-base` on the computer image)
 * appends a record of each activation to
 * `~/.local/state/macro-home/activations.jsonl`, and the image's rebuild
 * after an update appends one of its own. Each wake, as it ends, exports
 * the records it hasn't yet: `agent.home.switch` per activation and
 * `agent.home.rebuild` per rebuild, under the wake's span.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Disk } from '../context/disk.ts';
import { parseLines } from '../context/disk.ts';
import type { Trace } from './trace.ts';

const activation = z.object({
  kind: z.literal('activation'),
  /** Who ran it: the teammate's own switch, the image's rebuild, or the boot's activation. */
  source: z.enum(['switch', 'rebuild', 'boot']),
  /** The generation's profile link, `home-manager-<n>-link`. */
  generation: z.string(),
  at: z.number(),
  activationMs: z.number(),
  packages: z.number(),
  added: z.array(z.string()),
  removed: z.array(z.string()),
});

const rebuild = z.object({
  kind: z.literal('rebuild'),
  outcome: z.enum(['rebuilt', 'failed']),
  at: z.number(),
  durationMs: z.number(),
});

const record = z.discriminatedUnion('kind', [activation, rebuild]);
export type HomeRecord = z.infer<typeof record>;

/** Package names on a span: enough to see what changed, never unbounded. */
const names = (packages: readonly string[]): string =>
  packages.join(' ').slice(0, 1000);

/** One span for a record. */
export const spanRecord = (trace: Trace, entry: HomeRecord): Promise<void> =>
  match(entry)
    .with({ kind: 'activation' }, (switched) =>
      trace('agent.home.switch', async (span) => {
        span.set('agent.home.source', switched.source);
        span.set('agent.home.generation', switched.generation);
        span.set('agent.home.at', switched.at);
        span.set('agent.home.activation_ms', switched.activationMs);
        span.set('agent.home.packages', switched.packages);
        span.set('agent.home.added', switched.added.length);
        span.set('agent.home.removed', switched.removed.length);
        if (switched.added.length > 0)
          span.set('agent.home.added_names', names(switched.added));
        if (switched.removed.length > 0)
          span.set('agent.home.removed_names', names(switched.removed));
      })
    )
    .with({ kind: 'rebuild' }, (rebuilt) =>
      trace('agent.home.rebuild', async (span) => {
        span.set('agent.home.outcome', rebuilt.outcome);
        span.set('agent.home.at', rebuilt.at);
        span.set('agent.home.duration_ms', rebuilt.durationMs);
        if (rebuilt.outcome === 'failed') span.fail?.('rebuild');
      })
    )
    .exhaustive();

/**
 * Exports the records written since the last call, remembering how many
 * lines it has read in `cursor` beside the log. A log shorter than that was
 * started again, and is read from its start.
 */
export const homeSwitches =
  ({
    disk,
    trace,
    log,
  }: {
    readonly disk: Pick<Disk, 'read' | 'write'>;
    readonly trace: Trace;
    /** `activations.jsonl`; its cursor is `<log>.cursor`. */
    readonly log: string;
  }) =>
  async (): Promise<number> => {
    const text = await disk.read(log);
    if (text === undefined) return 0;
    const lines = text.split('\n').filter((line) => line.trim() !== '');
    const cursorFile = `${log}.cursor`;
    const read = Number.parseInt((await disk.read(cursorFile)) ?? '0', 10);
    const from = Number.isInteger(read) && read <= lines.length ? read : 0;
    if (from === lines.length) return 0;
    const fresh = parseLines(record, lines.slice(from).join('\n'));
    for (const entry of fresh) await spanRecord(trace, entry);
    await disk.write(cursorFile, `${lines.length}\n`);
    return fresh.length;
  };
