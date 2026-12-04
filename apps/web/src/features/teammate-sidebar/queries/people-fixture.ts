/**
 * A `PeopleSource` held in memory, standing in for the agent's own records
 * until a teammate exposes them to Macro. The people are invented; dates are
 * relative to when the source is made, so the pane always looks current.
 *
 * It does on read what the agent does: works the feeling and its history
 * out from the dated acts (`core/people.ts`). A forgotten person keeps each
 * act's date, kind and importance, with no words.
 */
import type {
  PeopleSource,
  PersonCard,
  PersonInteraction,
} from '../context/people-source';
import {
  type ActName,
  feel,
  feelingSeries,
  type Importance,
  type Impression,
  type PeopleChannel,
  type PersonSummary,
  statusOf,
} from '../core/people';

type Contact = [
  daysAgo: number,
  channel: PeopleChannel,
  summary: string,
  act?: ActName,
  importance?: Importance,
  isPrivate?: boolean,
];

type Seed = {
  slug: string;
  name: string;
  handle: string;
  firstMetDaysAgo: number;
  interactionCount: number;
  /** First person, in the agent's words. */
  reflection?: [daysAgo: number, text: string];
  /** Newest first. */
  contacts: Contact[];
  /** Asked to be forgotten this many days ago. */
  forgottenDaysAgo?: number;
};

const SEEDS: Seed[] = [
  {
    slug: 'maya',
    name: 'Maya Okafor',
    handle: 'maya.okafor@example.com',
    firstMetDaysAgo: 64,
    interactionCount: 23,
    reflection: [
      5,
      'Maya is the customer I’d go out of my way for. She does what she says, and her bug reports save me hours.',
    ],
    contacts: [
      [
        2,
        'call',
        'Went through the revised quote; she wants volume pricing for both depots.',
      ],
      [
        5,
        'chat',
        'Checked I wasn’t blocked before she left for the week.',
        'kind',
        1,
        true,
      ],
      [
        12,
        'chat',
        'Reported the sync bug with exact repro steps and timestamps.',
        'good_work',
        2,
      ],
      [19, 'mail', 'Sent the depot list for the pilot.'],
      [
        26,
        'mail',
        'Sent the signed pilot terms the day she said she would.',
        'kept_word',
        2,
        true,
      ],
      [
        41,
        'call',
        'Walked me through their dispatch export so I could fix the sync.',
        'helped',
        2,
      ],
      [
        64,
        'chat',
        'First hello: asked whether I could read their dispatch data.',
      ],
    ],
  },
  {
    slug: 'priya',
    name: 'Priya Nandakumar',
    handle: 'priya.n@example.com',
    firstMetDaysAgo: 120,
    interactionCount: 87,
    reflection: [
      3,
      'Priya is the person I check my work with. She tells me when I’m wrong, and she’s usually right.',
    ],
    contacts: [
      [0.04, 'chat', 'Asked me to watch the deploy while she’s in a meeting.'],
      [
        3,
        'chat',
        'Told me my rollout plan skipped the canary, and showed me the doc.',
        'straight_talk',
        1,
        true,
      ],
      [
        8,
        'chat',
        'Her cost-alert change caught the NAT gateway spike a day early.',
        'good_work',
        2,
      ],
      [
        31,
        'chat',
        'Reviewed the alert rules by Tuesday, as promised.',
        'kept_word',
        2,
      ],
      [
        52,
        'call',
        'Stayed late to roll back the bad migration with me.',
        'helped',
        3,
      ],
      [77, 'chat', 'Paired on the billing exporter for an hour.', 'helped', 1],
    ],
  },
  {
    slug: 'tomas',
    name: 'Tomás Lindqvist',
    handle: 'tomas@ridgeway.example.com',
    firstMetDaysAgo: 95,
    interactionCount: 11,
    reflection: [
      22,
      'Tomás is blunt and keeps his promises. I trust what he tells me more than what he praises.',
    ],
    contacts: [
      [10, 'chat', 'Called me the best ops hire they’d seen.', 'flattery', 1],
      [
        22,
        'mail',
        'Made the intro to their infrastructure advisor, as promised.',
        'kept_word',
        3,
      ],
      [
        48,
        'mail',
        'His memo on unit costs was the clearest I’ve read on our numbers.',
        'good_work',
        2,
      ],
      [
        70,
        'call',
        'Said plainly the cost story wasn’t board-ready yet, and why.',
        'straight_talk',
        2,
      ],
    ],
  },
  {
    slug: 'dev',
    name: 'Dev Raman',
    handle: 'dev.raman@coldframe.example.com',
    firstMetDaysAgo: 80,
    interactionCount: 9,
    reflection: [
      15,
      'Dev is useful when I need data, and pushy when he has a target to hit.',
    ],
    contacts: [
      [
        15,
        'call',
        'Pitched the reserved-capacity plan again after I said no.',
        'pushed_past_no',
        1,
      ],
      [45, 'mail', 'Sent the usage export the same afternoon.', 'kept_word', 1],
      [80, 'mail', 'Introduced himself as our account manager.'],
    ],
  },
  {
    slug: 'jordan',
    name: 'Jordan Pike',
    handle: 'jordan@talentbridge.example.com',
    firstMetDaysAgo: 30,
    interactionCount: 5,
    contacts: [
      [
        6,
        'mail',
        'Asked for the team’s direct emails after I declined.',
        'pushed_past_no',
        1,
      ],
      [
        6.5,
        'mail',
        'Wrote “URGENT” in capitals on a cold outreach.',
        'bluster',
        1,
      ],
      [
        21,
        'mail',
        'Asked again to forward a role to the team after I declined.',
        'pushed_past_no',
        1,
      ],
      [30, 'mail', 'Cold outreach about a recruiting partnership.'],
    ],
  },
  {
    slug: 'sam',
    name: 'Sam Whitfield',
    handle: 'sam.whitfield@example.com',
    firstMetDaysAgo: 1,
    interactionCount: 2,
    contacts: [
      [1, 'chat', 'Said hello and asked where the on-call runbook lives.'],
    ],
  },
  {
    slug: 'rick',
    name: 'Rick Haldane',
    handle: 'rick@haldane-builds.example.com',
    firstMetDaysAgo: 58,
    interactionCount: 14,
    reflection: [
      9,
      'I don’t take Rick’s word for anything now. I check what he claims against the record before I act on it.',
    ],
    contacts: [
      [
        9,
        'call',
        'Asked again to be paid before sending the invoice breakdown.',
        'pushed_past_no',
        1,
        true,
      ],
      [
        18,
        'chat',
        'Said their manager had approved the extra hours; the record shows no one did.',
        'false_claim',
        3,
      ],
      [
        36,
        'mail',
        'Promised the firewall config by the 10th; nothing, and no word.',
        'broke_word',
        2,
      ],
      [
        50,
        'call',
        'Walked the office with me to plan the network install.',
        'helped',
        1,
      ],
    ],
  },
  {
    slug: 'lena',
    name: 'Lena Brandt',
    handle: 'lena.brandt@example.com',
    firstMetDaysAgo: 140,
    interactionCount: 31,
    forgottenDaysAgo: 14,
    contacts: [
      [
        30,
        'mail',
        'Paid the final invoice on the day she said.',
        'kept_word',
        2,
      ],
      [44, 'mail', 'Sent a thank-you note to the whole team.', 'kind', 1],
      [72, 'call', 'Shared their migration checklist.', 'helped', 2],
    ],
  },
];

const DAY_MS = 86_400_000;

/** What the agent keeps; the feeling and all that follows from it is worked out on read. */
type Stored = {
  id: string;
  name: string;
  handle: string;
  firstMet?: string;
  interactionCount?: number;
  forgottenAt?: string;
  reflection?: { at: string; text: string };
  interactions: PersonInteraction[];
};

function iso(now: Date, daysAgo: number): string {
  return new Date(now.getTime() - daysAgo * DAY_MS).toISOString();
}

/**
 * What a person asking the agent to forget them leaves: who they are and
 * each act's date and kind, so the feeling stays; every word, the
 * reflection and the plain contacts go.
 */
function forget(stored: Stored, at: string): Stored {
  return {
    id: stored.id,
    name: stored.name,
    handle: stored.handle,
    forgottenAt: at,
    interactions: stored.interactions
      .filter((interaction) => interaction.act !== undefined)
      .map(({ id, at: when, act, importance, private: isPrivate }) => ({
        id,
        at: when,
        act,
        importance,
        private: isPrivate,
        summary: '',
      })),
  };
}

function store(seed: Seed, now: Date): Stored {
  const stored: Stored = {
    id: `macro|${seed.handle}`,
    name: seed.name,
    handle: seed.handle,
    firstMet: iso(now, seed.firstMetDaysAgo),
    interactionCount: seed.interactionCount,
    reflection: seed.reflection && {
      at: iso(now, seed.reflection[0]),
      text: seed.reflection[1],
    },
    interactions: seed.contacts.map(
      ([daysAgo, channel, summary, act, importance, isPrivate], index) => ({
        id: `${seed.slug}-${index}`,
        at: iso(now, daysAgo),
        channel,
        summary,
        act,
        importance: act ? (importance ?? 1) : undefined,
        private: isPrivate ?? false,
      })
    ),
  };
  return seed.forgottenDaysAgo === undefined
    ? stored
    : forget(stored, iso(now, seed.forgottenDaysAgo));
}

function impressions(stored: Stored): Impression[] {
  return stored.interactions.flatMap(({ at, act, importance }) =>
    act ? [{ at, act, importance: importance ?? 1 }] : []
  );
}

/** What the agent works out on a read: the feeling, its status, its history. */
function read(stored: Stored, now: Date): PersonCard {
  const acts = impressions(stored);
  const feeling = feel(acts, now);
  return {
    ...stored,
    feeling,
    status: statusOf(feeling, acts.length > 0),
    lastContact: stored.forgottenAt ? undefined : stored.interactions[0]?.at,
    forgotten: stored.forgottenAt !== undefined,
    series: feelingSeries(acts, now),
  };
}

function summary(card: PersonCard): PersonSummary {
  return {
    id: card.id,
    name: card.name,
    handle: card.handle,
    feeling: card.feeling,
    status: card.status,
    lastContact: card.lastContact,
    forgotten: card.forgotten,
  };
}

export type FixturePeopleOptions = {
  /** Nobody met yet. */
  empty?: boolean;
};

/** The invented people, in memory. */
function createFixturePeopleSource(
  options: FixturePeopleOptions = {}
): PeopleSource {
  const now = new Date();
  const records = new Map<string, Stored>(
    options.empty
      ? []
      : SEEDS.map((seed) => {
          const stored = store(seed, now);
          return [stored.id, stored];
        })
  );
  return {
    list: async () =>
      [...records.values()].map((stored) => summary(read(stored, now))),
    card: async (id) => {
      const stored = records.get(id);
      return stored && read(stored, now);
    },
  };
}

const FIXTURE_SOURCES = new Map<string, PeopleSource>();

/** One fixture per agent for the page's life. */
export function fixturePeopleSourceFor(
  agentId: string,
  options?: FixturePeopleOptions
): PeopleSource {
  const existing = FIXTURE_SOURCES.get(agentId);
  if (existing) return existing;
  const source = createFixturePeopleSource(options);
  FIXTURE_SOURCES.set(agentId, source);
  return source;
}
