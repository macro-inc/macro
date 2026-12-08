/**
 * What the agent is and can do, in the eval world: the real picture
 * (`about` capability) put together from the world's stand-ins: its own
 * mailbox's address, the tasks handed over before the run, no browser
 * probe (the eval's Chromium is the browser), and nothing connected. Its
 * usage is the real `usage` over a world that has spent nothing yet, and
 * its library the real `library` of a brain with no capabilities of its own.
 */
import { module } from '@macro-inc/muppet/core/capability';
import packageRoles from '../../behavior/agent/roles.json' with {
  type: 'json',
};
import { Roles } from '../../behavior/agent/roles.ts';
import type * as real from '../../behavior/capabilities/about/index.ts';
import {
  library,
  type MyCapabilities,
} from '../../behavior/capabilities/about/library.ts';
import {
  type AboutMe,
  picture,
} from '../../behavior/capabilities/about/picture.ts';
import {
  type MyUsage,
  periodStarts,
  usage,
} from '../../behavior/capabilities/about/usage.ts';
import { myEmailAddress } from './mailbox.ts';
import { mirror } from './mirror.ts';
import type { WorldContext } from './state.ts';

export const aboutMe = (context: WorldContext): Promise<AboutMe> =>
  picture(
    {
      ownerName: async () => 'Olive',
      teamName: async () => 'Eval',
      identityWritten: async () => false,
      browserReady: async () => true,
      screen: async () => ({ kind: 'you' }),
      mailbox: () => myEmailAddress(context),
      tasks: async () =>
        context.world.seed.handed.map(({ label }) => ({
          label,
          status: 'queued',
        })),
      schedules: async () => [],
      apps: async () => [],
      vault: async () => ({
        kind: 'closed',
        why: "secrets aren't turned on for this team",
      }),
      spentToday: async () => 0,
      pausedForCredits: async () => false,
      skills: async () => [],
      ownCapabilities: async () => [],
      voice: async () => 'aura-2-thalia-en',
    },
    {
      me: context.world.seed.me,
      name: 'Eval Teammate',
      owner: context.world.seed.owner,
      root: '.',
      roles: Roles.parse(packageRoles),
      budget: { perRunUsd: 5, perDayUsd: 50 },
    }
  );

export const myUsage = (context: WorldContext): Promise<MyUsage> =>
  usage(
    {
      metered: async () => ({
        todayUsd: 0,
        last7DaysUsd: 0,
        last30DaysUsd: 0,
        countedLast30DaysUsd: 0,
      }),
      meteredGlance: () => undefined,
      runs: async (days) =>
        Array.from({ length: days }, () => ({ day: '', runs: [] })),
      jobs: async () =>
        context.world.seed.handed.map(() => ({
          status: 'queued',
          outcome: undefined,
          endedAt: undefined,
        })),
      pausedForCredits: async () => false,
    },
    {
      budget: { perRunUsd: 5, perDayUsd: 50 },
      since: periodStarts(Temporal.Now.instant(), 'UTC'),
    }
  );

/** The agent's own library, in a world where it has written nothing yet. */
export const myCapabilities = (
  _context: WorldContext
): Promise<MyCapabilities> =>
  library({ own: async () => [], lastCheck: async () => undefined });

export const aboutModule = module({
  name: 'about',
  summary:
    'What you are and can do right now, and what you cost and have done.',
  file: import.meta.path,
  functions: mirror<typeof real>()({ aboutMe, myUsage, myCapabilities }),
});
