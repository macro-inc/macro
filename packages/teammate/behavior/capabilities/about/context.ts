/**
 * Where the picture of the agent is read from: each port asks the area that
 * owns that part, as it is now. Built once the other areas are, in
 * `behavior/index.ts`.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Module } from '@macro-inc/muppet/core/capability';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { agentLedger, type CreditsTold, dayAt } from '../../agent/budget.ts';
import { devToolsAnswer } from '../../context/desktop-ready.ts';
import { parseLines } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { voiceFile } from '../calls/config.ts';
import { voiceModel } from '../calls/voices.ts';
import { readIdentity } from '../identity/index.ts';
import type { JobStore } from '../jobs/store.ts';
import { TestLine } from '../jobs/tests.ts';
import type { Mailbox } from '../mailbox/macro.ts';
import { failureText, type McpPorts, servers } from '../mcp/index.ts';
import type { ScreenPorts } from '../screen/context.ts';
import { advisedDrive } from '../screen/control.ts';
import { refusal } from '../secrets/index.ts';
import type { SecretsPorts } from '../secrets/ports.ts';
import type { Skills } from '../skills/index.ts';
import type { LibraryPorts } from './library.ts';
import type { AboutFacts, AboutPorts } from './picture.ts';
import {
  type DayRuns,
  meteredCache,
  meteredOf,
  type UsagePorts,
} from './usage.ts';

/** Tasks that are still the agent's to do or answer. */
const open = new Set(['queued', 'running', 'blocked', 'paused']);

export type AboutSources = {
  readonly mailbox: Pick<Mailbox, 'info'>;
  readonly jobs: Pick<JobStore, 'list'>;
  readonly schedules: Pick<Schedules, 'list'>;
  readonly mcp: McpPorts;
  readonly secrets: Pick<SecretsPorts, 'vault'>;
  readonly screen: Pick<ScreenPorts, 'observe'>;
  readonly skills: Pick<Skills, 'list' | 'guides'>;
  readonly credits: Pick<CreditsTold, 'read'>;
  /** The agent's own capabilities, as loaded from its repository (`context/own.ts`). */
  readonly own: readonly Module[];
};

/**
 * The agent's own capabilities with the tests beside each, and the latest
 * check land ran (the last line of the newest tests digest).
 */
export const libraryPorts = (
  base: Pick<Base, 'disk' | 'join' | 'state'>,
  own: readonly Module[]
): LibraryPorts => ({
  own: () =>
    Promise.all(
      own.map(async (capability) => {
        const directory = capability.file.slice(
          0,
          capability.file.lastIndexOf('/')
        );
        const tests = (
          await base.disk.list(base.join(directory, 'test'))
        ).filter((name) => name.endsWith('.test.ts'));
        return {
          name: capability.name,
          summary: capability.summary,
          functions: Object.keys(capability.functions),
          tests,
        };
      })
    ),
  lastCheck: async () => {
    const directory = base.join(base.state.jobs, 'tests');
    const newest = (await base.disk.list(directory))
      .filter((name) => name.endsWith('.jsonl'))
      .at(-1);
    if (newest === undefined) return undefined;
    return parseLines(
      TestLine,
      await base.disk.read(base.join(directory, newest))
    ).at(-1);
  },
});

export const aboutPorts = (
  base: Base,
  sources: AboutSources,
  library: LibraryPorts
): AboutPorts => ({
  ownerName: async () =>
    (await base.macro()).users.byId(base.config.owner).name(),
  teamName: async () => (await (await base.macro()).teams.current()).name(),
  identityWritten: async () => (await readIdentity(base)) !== undefined,
  browserReady: devToolsAnswer(base.browserEndpoint),
  screen: async () => {
    const { advisory, drive } = await sources.screen.observe();
    return advisedDrive(advisory).driving
      ? { kind: 'person', name: drive?.driver.name ?? undefined }
      : { kind: 'you' };
  },
  mailbox: () => sources.mailbox.info(),
  tasks: async () =>
    (await sources.jobs.list()).digests
      .filter(({ status }) => open.has(status))
      .map(({ label, status }) => ({ label, status })),
  schedules: async () =>
    (await sources.schedules.list())
      // The runtime's own machinery (`internal`) isn't the agent's to tell.
      .filter(({ schedule }) => schedule.internal !== true)
      .map(({ name, next }) => ({ name, next })),
  apps: async () => {
    const listed = await servers({ mcp: sources.mcp });
    if (listed.kind !== 'ok') throw new Error(failureText(listed));
    return listed.servers.map(({ name, kind }) => ({ name, kind }));
  },
  vault: async () => {
    const { vault } = sources.secrets;
    const found = await vault.search(await vault.team(), {
      query: '',
      limit: 1,
    });
    return found.kind === 'ok'
      ? { kind: 'open' }
      : {
          kind: 'closed',
          why: refusal(found.code, {
            name: 'passwords',
            scope: 'team',
            doing: 'search',
          }),
        };
  },
  spentToday: () =>
    agentLedger(base).spent(dayAt(base.clock.now(), base.config.timeZone)),
  pausedForCredits: async () => (await sources.credits.read()) !== undefined,
  skills: async () => [
    ...(await sources.skills.list())
      .filter(({ off }) => off === undefined)
      .map(({ skill }) => skill.name),
    ...sources.skills.guides().map(({ name }) => name),
  ],
  ownCapabilities: async () =>
    (await library.own()).map(({ name, tests }) => ({
      name,
      tested: tests.length > 0,
    })),
  voice: async () =>
    voiceModel(await base.disk.read(base.join(base.config.root, voiceFile))),
});

/** How long Macro's meter, as read for each wake's section, is kept. */
const meteredTtlMs = 10 * 60_000;

export const usagePorts = (
  base: Base,
  sources: Pick<AboutSources, 'jobs' | 'credits'>
): UsagePorts => {
  const ledger = agentLedger(base);
  return {
    ...meteredCache({
      read: async () => meteredOf(await (await base.macro()).me.agentUsage()),
      now: () => base.clock.now().epochMilliseconds,
      ttlMs: meteredTtlMs,
    }),
    runs: (days) => {
      const today = dayAt(base.clock.now(), base.config.timeZone);
      return Promise.all(
        Array.from({ length: days }, async (_, before): Promise<DayRuns> => {
          const day = today.subtract({ days: before });
          return {
            day: day.toString(),
            runs: (await ledger.spends(day)).map(({ event, costUsd }) => ({
              event,
              costUsd,
            })),
          };
        })
      );
    },
    jobs: async () =>
      (await sources.jobs.list()).digests.map(({ status, run }) => ({
        status,
        outcome: run?.outcome,
        endedAt: run?.endedAt,
      })),
    pausedForCredits: async () => (await sources.credits.read()) !== undefined,
  };
};

/** What is known of the agent without asking anything. */
export const aboutFacts = ({ config }: Pick<Base, 'config'>): AboutFacts => ({
  me: config.me,
  name: config.identity.name,
  owner: config.owner,
  root: config.root,
  roles: config.roles,
  budget: config.budget,
});

/** The about area's context: `about`, the ports of the agent's picture, `usage`, of what it costs and did, and `library`, of its own capabilities. */
export const aboutContext = (base: Base, sources: AboutSources) => {
  const library = libraryPorts(base, sources.own);
  return behavior<Base>().decorate({
    about: aboutPorts(base, sources, library),
    usage: usagePorts(base, sources),
    library,
  });
};

export type AboutContext = ContextOf<ReturnType<typeof aboutContext>>;
