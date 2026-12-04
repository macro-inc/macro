/**
 * The issue reports' context: the agent's relay, its spans and log, the wake
 * a script runs in, the runtime it runs, and its owner's DM. The only file of
 * the area that touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import packageJson from '../../../package.json' with { type: 'json' };
import { harnessTimeoutMs } from '../../context/harness.ts';
import type { Base } from '../../context/index.ts';
import { wakeVariable } from '../secrets/config.ts';
import type { IssuePorts, Told } from './wire.ts';

/** How long filing waits for its line to the owner before going on. */
const ownerLineTimeoutMs = 10_000;

/** The longest runtime id kept: an update's `<version>:<digest>` is cut short. */
const runtimeIdMax = 40;

/** `send`, waited on for at most `ms`. */
const within = (ms: number, send: () => Promise<void>): Promise<Told> =>
  new Promise((resolve) => {
    const timer = setTimeout(() => resolve('timed_out'), ms);
    send().then(
      () => {
        clearTimeout(timer);
        resolve('sent');
      },
      () => {
        clearTimeout(timer);
        resolve('failed');
      }
    );
  });

/** The ports, for any area that files a report on its own (the mailbox, a task's blocker). */
export const issuePorts = (
  base: Pick<Base, 'relay' | 'trace' | 'log' | 'macro' | 'config'>
): IssuePorts => ({
  relay: base.relay,
  fetch: (request) => fetch(request),
  trace: base.trace,
  timeoutMs: harnessTimeoutMs,
  log: base.log,
  wakeId: () => {
    const given = process.env[wakeVariable];
    return given === undefined || given === '' ? undefined : given;
  },
  id: () => Bun.randomUUIDv7(),
  runtimeVersion: () => {
    const runtime = process.env.MACRO_AGENT_RUNTIME_ID;
    return runtime === undefined || runtime === ''
      ? packageJson.version
      : `${packageJson.version}/${runtime.slice(0, runtimeIdMax)}`;
  },
  tellOwner: (text) =>
    within(ownerLineTimeoutMs, async () => {
      const client = await base.macro();
      const channel = await client.channels.dm(
        client.users.byId(base.config.owner)
      );
      await channel.send(text);
    }),
});

export const issuesContext = (base: Base) =>
  behavior<Base>().decorate({ issues: issuePorts(base) });

export type IssuesContext = ContextOf<ReturnType<typeof issuesContext>>;
