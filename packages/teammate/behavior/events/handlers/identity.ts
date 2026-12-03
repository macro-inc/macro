import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import {
  type Needs,
  owner,
  readIdentity,
} from '../../capabilities/identity/index.ts';
import {
  givenName,
  introduce,
  introduceFallback,
  known,
  packagedHello,
  unknown,
} from '../../capabilities/identity/prompt.ts';
import type { Base } from '../../context/index.ts';
import type { Section } from './prompt.ts';

/** The one-off schedule that wakes a new agent to introduce itself. */
export const introduction = 'introduce';
/** How many first wakes may try to say hello before the fallback line goes instead. */
const introductionTries = 3;
/** Written once the owner has the new agent's hello, so a restart never says it again. */
const introducedFile = 'introduced';

/**
 * A new agent says hello to its owner once, on its first start: it is woken
 * to DM them, whether or not its owner described it when they invited it
 * (with a description it introduces itself by it; without, it says it doesn't
 * know yet what it is for). The wake owes the owner that DM: one that ends
 * without it is tried again, and after the last try the owner gets a fixed
 * hello, so a new agent always says hello. The marker is written only once
 * the owner has it, and a restart mid-introduction keeps the schedule it
 * already has. The wake is handed the script that sends the hello
 * (`packagedHello`), so it posts in one script, with nothing to look up
 * first.
 */
export const ensureIntroduction = async (
  context: Needs & {
    readonly disk: Pick<Base['disk'], 'read' | 'write' | 'exists'>;
    readonly clock: Base['clock'];
    readonly config: {
      readonly identity: Pick<Base['config']['identity'], 'name'>;
    };
  },
  schedules: Pick<Schedules, 'set' | 'list'>
): Promise<void> => {
  const marker = context.join(context.state.memory(owner), introducedFile);
  if (await context.disk.exists(marker)) return;
  if ((await schedules.list()).some(({ name }) => name === introduction))
    return;
  const described = (await readIdentity(context)) !== undefined;
  const set = await schedules.set(introduction, {
    at: isoText(context.clock.now()),
    internal: true,
    why: "A new agent's first wake: it says hello to its owner.",
    data: {
      wake: introduce(described, packagedHello),
      owesOwnerDm: {
        fallback: introduceFallback(
          givenName(context.config.identity.name),
          described
        ),
        tries: introductionTries,
        attempt: 1,
        deliveredFile: marker,
      },
    },
  });
  if (set.kind === 'invalid') throw new Error(set.error);
};

/** Each wake uses saved identity when present and the configured name otherwise. */
export const showIdentity: Section<
  Needs & { readonly config: Pick<Base['config'], 'identity'> }
> = async ({ add }, context) => {
  const identity = await readIdentity(context);
  add(
    identity === undefined
      ? unknown(givenName(context.config.identity.name))
      : known(identity)
  );
};
