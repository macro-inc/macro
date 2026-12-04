/**
 * Every wake says what the agent is and what it can do now, briefly, from
 * what is cheap to know: its name, its owner's and team's names and its
 * email address (each asked once, then kept for the life of the process),
 * whether its browser answers, its call voice (as its next call reads it,
 * from the remote's main), and what it
 * spent: today from its ledger (a file), the last 30 days from Macro's meter
 * as last read (never waited on: a stale read is refreshed behind the wake).
 * The full picture is `aboutMe`, the full usage `myUsage`. Its span
 * (`agent.about.section`) says which of them were known this wake.
 */
import type { AboutPorts } from '../../capabilities/about/picture.ts';
import { aboutSection } from '../../capabilities/about/prompt.ts';
import type { UsagePorts } from '../../capabilities/about/usage.ts';
import type { BehaviorSettingsPorts } from '../../capabilities/settings/context.ts';
import type { Base } from '../../context/index.ts';
import type { Section } from './prompt.ts';

/** How long the browser probe may take before the section leaves it out. */
const browserProbeMs = 1_000;

/**
 * A read kept once it has answered with a value; one that failed or had
 * none is asked again next time, and is left out of this wake's section
 * (its span says so).
 */
const kept = <Value>(read: () => Promise<Value | undefined>) => {
  let answered: Value | undefined;
  return async (): Promise<Value | undefined> => {
    if (answered !== undefined) return answered;
    answered = await read().catch(() => undefined);
    return answered;
  };
};

const glimpses = new WeakMap<
  AboutPorts,
  {
    readonly owner: () => Promise<string | undefined>;
    readonly team: () => Promise<string | undefined>;
    readonly email: () => Promise<string | undefined>;
  }
>();

const glimpseOf = (about: AboutPorts) => {
  const known = glimpses.get(about);
  if (known !== undefined) return known;
  const mailbox = kept(about.mailbox);
  const reads = {
    owner: kept(about.ownerName),
    team: kept(about.teamName),
    email: async () => (await mailbox())?.address,
  };
  glimpses.set(about, reads);
  return reads;
};

const answersWithin = async (
  probe: () => Promise<boolean>,
  timeoutMs: number
): Promise<boolean> => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      probe().catch(() => false),
      new Promise<boolean>((resolve) => {
        timer = setTimeout(() => resolve(false), timeoutMs);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
};

export const showAbout: Section<{
  readonly about: AboutPorts;
  readonly usage: Pick<UsagePorts, 'meteredGlance'>;
  readonly behaviorSettings: Pick<BehaviorSettingsPorts, 'read'>;
  readonly trace: Base['trace'];
  readonly config: {
    readonly identity: Pick<Base['config']['identity'], 'name'>;
  };
}> = async ({ add }, context) => {
  const reads = glimpseOf(context.about);
  await context.trace('agent.about.section', async (span) => {
    const [owner, team, email, computer, voice, behavior, spentToday] =
      await Promise.all([
        reads.owner(),
        reads.team(),
        reads.email(),
        answersWithin(context.about.browserReady, browserProbeMs),
        // Read each wake: the agent can change it.
        context.about.voice().catch(() => undefined),
        context.behaviorSettings.read(),
        context.about.spentToday().catch(() => undefined),
      ]);
    const metered = context.usage.meteredGlance();
    span.set('about.owner_known', owner !== undefined);
    span.set('about.team_known', team !== undefined);
    span.set('about.email_known', email !== undefined);
    span.set('about.computer', computer);
    span.set('about.voice_known', voice !== undefined);
    span.set('about.spent_today_known', spentToday !== undefined);
    span.set('about.metered_known', metered !== undefined);
    add(
      aboutSection({
        name: context.config.identity.name,
        owner,
        team,
        email,
        computer,
        voice,
        settings: behavior.settings,
        spend: {
          todayUsd: spentToday,
          last30DaysUsd: metered?.last30DaysUsd,
        },
      })
    );
  });
};
