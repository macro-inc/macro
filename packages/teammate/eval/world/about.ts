/**
 * What the agent is and can do, in the eval world: the real picture
 * (`about` capability) put together from the world's stand-ins: its own
 * mailbox's address, the tasks handed over before the run, no browser
 * probe (the eval's Chromium is the browser), and nothing connected. Its
 * usage is the real `usage` over a world that has spent nothing yet.
 */
import { module } from '@macro-inc/muppet/core/capability';
import packageRoles from '../../behavior/agent/roles.json' with {
  type: 'json',
};
import { Roles } from '../../behavior/agent/roles.ts';
import type * as real from '../../behavior/capabilities/about/index.ts';
import {
  type AboutMe,
  picture,
} from '../../behavior/capabilities/about/picture.ts';
import { settingsFile } from '../../behavior/context/config.ts';
import {
  ownerTimeZoneIn,
  withOwnerTimeZone,
} from '../../behavior/context/settings.ts';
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

/** The real recording, in the run's own checkout's agent.json. */
export const setOwnerTimeZone = async (
  context: WorldContext,
  { timeZone }: { readonly timeZone: string }
): Promise<{ readonly timeZone: string }> => {
  const file = Bun.file(context.join(context.world.root, settingsFile));
  const text = withOwnerTimeZone(
    (await file.exists()) ? await file.text() : undefined,
    timeZone
  );
  await Bun.write(file, text);
  return { timeZone: ownerTimeZoneIn(text) ?? timeZone };
};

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

export const aboutModule = module({
  name: 'about',
  summary:
    "What you are and can do right now, what you cost and have done, and your owner's time zone.",
  file: import.meta.path,
  functions: mirror<typeof real>()({ aboutMe, myUsage, setOwnerTimeZone }),
});
