/**
 * Every wake says what the agent is and what it can do now, briefly, from
 * what is cheap to know: its name, its owner's and team's names and its
 * email address (each asked once, then kept for the life of the process),
 * and whether its browser answers. The full picture is `aboutMe`.
 */

import type { AboutPorts } from '../../capabilities/about/picture.ts';
import { aboutSection } from '../../capabilities/about/prompt.ts';
import type { Base } from '../../context/index.ts';
import type { Section } from './prompt.ts';

/** How long the browser probe may take before the section leaves it out. */
const browserProbeMs = 1_000;

/** A read kept once it has answered; one that failed is asked again next time. */
const kept = <Value>(read: () => Promise<Value>) => {
  let answered: { readonly value: Value } | undefined;
  return async (): Promise<Value | undefined> => {
    if (answered !== undefined) return answered.value;
    try {
      const value = await read();
      answered = { value };
      return value;
    } catch {
      return undefined;
    }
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
  readonly config: {
    readonly identity: Pick<Base['config']['identity'], 'name'>;
  };
}> = async ({ add }, context) => {
  const reads = glimpseOf(context.about);
  const [owner, team, email, computer] = await Promise.all([
    reads.owner(),
    reads.team(),
    reads.email(),
    answersWithin(context.about.browserReady, browserProbeMs),
  ]);
  add(
    aboutSection({
      name: context.config.identity.name,
      owner,
      team,
      email,
      computer,
    })
  );
};
