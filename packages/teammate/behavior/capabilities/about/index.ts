/**
 * What the agent is and can do, now: its account, owner and team, its
 * computer, its email, Macro, its tasks and schedules, the apps its owner
 * connected, its team's passwords, its models and budget, and how to ask its
 * owner. Read from the areas that own each part (`picture.ts`), so it never
 * lists what isn't there. The short form is on every wake
 * (`events/handlers/about.ts`).
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '../../context/index.ts';
import { aboutFacts } from './context.ts';
import { type LibraryPorts, library, type MyCapabilities } from './library.ts';
import { type AboutMe, type AboutPorts, picture } from './picture.ts';
import { type MyUsage, periodStarts, type UsagePorts, usage } from './usage.ts';

export type AboutNeeds = Pick<Base, 'config' | 'trace' | 'clock'> & {
  readonly about: AboutPorts;
  readonly usage: UsagePorts;
  readonly library: LibraryPorts;
};

/**
 * Everything you are and can do right now, read live: who you are and work
 * for, your computer, your email address, what you use in Macro, your tasks
 * and schedules, the apps and MCP servers connected for you, your team's
 * passwords, your models, your budget and today's spend, your skills, the
 * capabilities you wrote yourself (and which have no test), what is yours
 * to change (almost everything), and how to ask your owner. Only what is
 * available is listed; `unavailable`
 * says what isn't, and why. Use it to answer "what can you do?", and before
 * saying you can't do something.
 */
export const aboutMe = (
  context: Pick<AboutNeeds, 'about' | 'config' | 'trace'>
): Promise<AboutMe> =>
  context.trace('agent.about', async (span) => {
    const about = await picture(context.about, aboutFacts(context));
    span.set('about.unavailable', about.unavailable.length);
    span.set(
      'about.unavailable_parts',
      about.unavailable.map(({ part }) => part).join(',')
    );
    return about;
  });

/**
 * What you cost and have done lately: Macro's meter of your model calls
 * (today, the last 7 and the last 30 days, and the part counted against
 * your owner's AI allowance), your own ledger of finished runs by kind of
 * wake, your budget caps and what today's leaves, whether you are paused for
 * AI credits, and your jobs (open now, and how those that ended in each
 * period ended). Use it when someone asks what you cost or have done, and
 * before taking on costly work near your caps.
 */
export const myUsage = (context: {
  readonly usage: UsagePorts;
  readonly config: Pick<Base['config'], 'budget' | 'timeZone'>;
  readonly trace: Base['trace'];
  readonly clock: Pick<Base['clock'], 'now'>;
}): Promise<MyUsage> =>
  context.trace('agent.about.usage', async (span) => {
    const answered = await usage(context.usage, {
      budget: context.config.budget,
      since: periodStarts(context.clock.now(), context.config.timeZone),
    });
    span.set('usage.unavailable', answered.unavailable.length);
    span.set('usage.metered', answered.metered !== undefined);
    if (answered.runs !== undefined) {
      span.set('usage.wakes_30_days', answered.runs.last30Days.wakes);
      span.set(
        'usage.kinds_30_days',
        Object.keys(answered.runs.last30Days.byKind).length
      );
    }
    if (answered.jobs !== undefined) {
      span.set('usage.jobs_done_30_days', answered.jobs.ended.last30Days.done);
    }
    return answered;
  });

/**
 * Your own library: every capability you wrote yourself
 * (`capabilities/<name>/`), its functions, the tests beside it, which have
 * none (`untested`), and how the latest check land ran on your brain came
 * out. Read it before writing a script or a new capability: call what is
 * already there, and give an untested one its test before changing it.
 */
export const myCapabilities = (context: {
  readonly library: LibraryPorts;
  readonly trace: Base['trace'];
}): Promise<MyCapabilities> =>
  context.trace('agent.about.capabilities', async (span) => {
    const answered = await library(context.library);
    span.set('library.capabilities', answered.capabilities.length);
    span.set('library.untested', answered.untested.length);
    span.set(
      'library.functions',
      answered.capabilities.reduce(
        (total, { functions }) => total + functions.length,
        0
      )
    );
    if (answered.lastCheck !== undefined)
      span.set('library.last_check', answered.lastCheck.outcome);
    return answered;
  });

export const aboutModule = module({
  name: 'about',
  summary:
    'What you are and can do right now (your computer, email, Macro, tasks, connected apps, passwords, models and budget), what you cost and have done lately, and the library of capabilities you wrote yourself.',
  file: import.meta.path,
  functions: { aboutMe, myUsage, myCapabilities },
});

export const aboutCapabilities = behavior<AboutNeeds>().capability(aboutModule);
