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
  unknown,
} from '../../capabilities/identity/prompt.ts';
import type { Base } from '../../context/index.ts';
import type { Section } from './prompt.ts';

/** The one-off schedule that wakes a new agent to introduce itself. */
export const introduction = 'introduce';
/** How many first wakes may try to say hello before the fallback line goes instead. */
const introductionTries = 3;
/** Written once the introduction has been scheduled, so a restart doesn't ask again. */
const introducedFile = 'introduced';

/**
 * A new agent introduces itself once: the first time it runs with nothing
 * written about who it is, it is woken to ask its owner. The wake owes the
 * owner that DM: one that ends without it is tried again, and after the last
 * try the owner gets a fixed hello, so a new agent always says hello. An
 * agent that already knows who it is, or has already been asked to, is left
 * alone.
 */
export const ensureIntroduction = async (
  context: Needs & {
    readonly disk: Pick<Base['disk'], 'read' | 'write' | 'exists'>;
    readonly clock: Base['clock'];
    readonly config: {
      readonly identity: Pick<Base['config']['identity'], 'name'>;
    };
  },
  schedules: Pick<Schedules, 'set'>
): Promise<void> => {
  const marker = context.join(context.state.memory(owner), introducedFile);
  if (await context.disk.exists(marker)) return;
  if ((await readIdentity(context)) === undefined) {
    const set = await schedules.set(introduction, {
      at: isoText(context.clock.now()),
      why: "A new agent's first wake: it asks its owner who it is.",
      data: {
        wake: introduce,
        owesOwnerDm: {
          fallback: introduceFallback(givenName(context.config.identity.name)),
          tries: introductionTries,
          attempt: 1,
        },
      },
    });
    if (set.kind === 'invalid') throw new Error(set.error);
  }
  await context.disk.write(marker, `${isoText(context.clock.now())}\n`);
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
