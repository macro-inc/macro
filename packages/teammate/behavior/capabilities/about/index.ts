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
import { ownerTimeZoneIn, withOwnerTimeZone } from '../../context/settings.ts';
import { aboutFacts } from './context.ts';
import { type AboutMe, type AboutPorts, picture } from './picture.ts';

export type AboutNeeds = Pick<Base, 'config' | 'trace' | 'disk'> & {
  readonly about: AboutPorts;
};

/**
 * Everything you are and can do right now, read live: who you are and work
 * for, your computer, your email address, what you use in Macro, your tasks
 * and schedules, the apps and MCP servers connected for you, your team's
 * passwords, your models, your budget and today's spend, your skills, and
 * how to ask your owner. Only what is available is listed; `unavailable`
 * says what isn't, and why. Use it to answer "what can you do?", and before
 * saying you can't do something.
 */
export const aboutMe = (context: AboutNeeds): Promise<AboutMe> =>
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
 * Records your owner's time zone once they have told you where they are:
 * an IANA name, such as `America/New_York` or `Europe/Paris` (`Etc/UTC` for
 * UTC), in `agent.json`; commit it as you commit your own changes. From
 * your next prompt on you are shown the time there. Your daily limits, and
 * schedules that name no `tz` of their own, follow it from your next start,
 * so give a schedule for them its `tz`. Throws for a name that isn't a time
 * zone. Returns the zone recorded.
 */
export const setOwnerTimeZone = (
  context: AboutNeeds,
  { timeZone }: { readonly timeZone: string }
): Promise<{ readonly timeZone: string }> =>
  context.trace('agent.owner_time_zone', async () => {
    const file = context.config.settings;
    const text = withOwnerTimeZone(await context.disk.read(file), timeZone);
    await context.disk.write(file, text);
    return { timeZone: ownerTimeZoneIn(text) ?? timeZone };
  });

export const aboutModule = module({
  name: 'about',
  summary:
    "What you are and can do right now: your computer, email, Macro, tasks, connected apps, passwords, models and budget; and your owner's time zone.",
  file: import.meta.path,
  functions: { aboutMe, setOwnerTimeZone },
});

export const aboutCapabilities = behavior<AboutNeeds>().capability(aboutModule);
