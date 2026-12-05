/**
 * The harness standing in for a teammate's computer in the browser fixture:
 * invented people, answered in the harness's wire shapes, so the pane's real
 * adapter (`queries/harness-people-source.ts`) maps them. Dates are relative
 * to when the page loads, so the pane always looks current.
 *
 * It does on read what the teammate's computer does: works the feeling and
 * its history out from the dated acts, with the capability's act table
 * copied here. A forgotten person keeps each act's date, kind and
 * importance, with no words; a private act never shows its note to the
 * owner. Plain contacts that moved nothing count towards last contact and
 * the interaction count only, as the teammate's `seen` does.
 */
import type { FetchWithTokenErrorCode } from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import type {
  PeopleAnswer,
  PersonAnswer,
  PersonRow,
  PersonView,
} from '@service-agent-harness/generated/schemas';
import { err, ok } from 'neverthrow';
import { type Feeling, type PeopleChannel, stanceOf } from '../core/people';
import type { HarnessPeopleClient } from '../queries/harness-people-source';

const DIMENSIONS = ['like', 'trust', 'respect'] as const;
type Importance = 1 | 2 | 3;

type Act = Feeling & {
  /** Days until its weight halves; 0 for an act that moves nothing. */
  readonly halfLife: number;
};

/**
 * The capability's act table (`rules.ts`), copied for the invented people,
 * plus one act the web has no words for, to show how it reads.
 */
const ACTS = {
  helped: { like: 10, trust: 6, respect: 6, halfLife: 60 },
  kept_word: { like: 1, trust: 10, respect: 3, halfLife: 90 },
  good_work: { like: 2, trust: 0, respect: 10, halfLife: 60 },
  straight_talk: { like: 0, trust: 6, respect: 5, halfLife: 60 },
  kind: { like: 10, trust: 2, respect: 0, halfLife: 30 },
  broke_word: { like: -3, trust: -18, respect: -6, halfLife: 180 },
  false_claim: { like: -4, trust: -20, respect: -8, halfLife: 180 },
  undermined: { like: -10, trust: -15, respect: -5, halfLife: 180 },
  pushed_past_no: { like: -4, trust: 0, respect: -4, halfLife: 30 },
  contempt: { like: -15, trust: 0, respect: -8, halfLife: 90 },
  flattery: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  told_how_to_feel: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  gossip: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  bluster: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  shared_credit: { like: 4, trust: 2, respect: 4, halfLife: 60 },
} as const satisfies Record<string, Act>;

type ActName = keyof typeof ACTS;

/** One dated thing a person did, as the agent saw it. */
type Impression = {
  readonly at: string;
  readonly act: ActName;
  readonly importance: Importance;
};

const DAY_MS = 86_400_000;
/** Importance 3 counts more, and fades four times slower. */
const STRENGTH: Readonly<Record<Importance, number>> = { 1: 0.5, 2: 1, 3: 1.5 };
const LASTING: Readonly<Record<Importance, number>> = { 1: 1, 2: 1, 3: 4 };
/** The same act again inside this many days counts 1/2, 1/3, ... */
const STACK_DAYS = 30;

function daysBetween(from: string, to: Date): number {
  return (to.getTime() - Date.parse(from)) / DAY_MS;
}

/**
 * How the agent feels about someone at `now`, -100..100 per dimension, from
 * the impressions made by then, as the capability's `feel` does.
 */
function feel(impressions: readonly Impression[], now: Date): Feeling {
  const sorted = impressions
    .filter((impression) => daysBetween(impression.at, now) >= 0)
    .toSorted((a, b) => Date.parse(a.at) - Date.parse(b.at));
  const seen = new Map<ActName, number[]>();
  const sums = { like: 0, trust: 0, respect: 0 };
  for (const impression of sorted) {
    const act: Act = ACTS[impression.act];
    const at = Date.parse(impression.at);
    const before = (seen.get(impression.act) ?? []).filter(
      (earlier) => (at - earlier) / DAY_MS < STACK_DAYS
    );
    seen.set(impression.act, [...before, at]);
    if (act.halfLife === 0) continue;
    const halfLife = act.halfLife * LASTING[impression.importance];
    const left = 0.5 ** (daysBetween(impression.at, now) / halfLife);
    const weight =
      (STRENGTH[impression.importance] * left) / (before.length + 1);
    for (const dimension of DIMENSIONS)
      sums[dimension] += act[dimension] * weight;
  }
  // A soft ceiling at ±100; `+ 0` so nothing is ever minus zero.
  const squash = (sum: number) => Math.round(100 * Math.tanh(sum / 60)) + 0;
  return {
    like: squash(sums.like),
    trust: squash(sums.trust),
    respect: squash(sums.respect),
  };
}

/** The feeling each day over the last `days`, oldest first, ending at `now`. */
function feelingSeries(
  impressions: readonly Impression[],
  now: Date,
  days = 90
): PersonView['series'] {
  const points: PersonView['series'] = [];
  for (let back = days; back >= 0; back -= 1) {
    const at = new Date(now.getTime() - back * DAY_MS);
    points.push({ at: at.toISOString(), ...feel(impressions, at) });
  }
  return points;
}

type Contact = [
  daysAgo: number,
  /** Null: recorded before channels were. */
  channel: PeopleChannel | null,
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
      // Recorded before channels were: no channel.
      [77, null, 'Paired on the billing exporter for an hour.', 'helped', 1],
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
      // An act this build of the web has no words for.
      [
        16,
        'mail',
        'Named my alert work to his board before his own team’s.',
        'shared_credit',
        2,
      ],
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

function iso(now: Date, daysAgo: number): string {
  return new Date(now.getTime() - daysAgo * DAY_MS).toISOString();
}

type Event = {
  id: string;
  at: string;
  channel: PeopleChannel | null;
  summary: string;
  act: ActName;
  importance: Importance;
  private: boolean;
};

/** The notable events, newest first; plain contacts aren't kept. */
function eventsOf(seed: Seed, now: Date): Event[] {
  return seed.contacts.flatMap(
    ([daysAgo, channel, summary, act, importance, isPrivate], index) =>
      act
        ? [
            {
              id: `${seed.slug}-${index}`,
              at: iso(now, daysAgo),
              channel,
              summary,
              act,
              importance: importance ?? 1,
              private: isPrivate ?? false,
            },
          ]
        : []
  );
}

function moved(act: ActName): Feeling {
  const { like, trust, respect } = ACTS[act];
  return { like, trust, respect };
}

function row(seed: Seed, now: Date): PersonRow {
  const events = eventsOf(seed, now);
  const forgotten = seed.forgottenDaysAgo !== undefined;
  const lastContact = seed.contacts[0];
  const feeling = feel(events, now);
  return {
    key: seed.slug,
    userId: `macro|${seed.handle}`,
    name: seed.name,
    feeling,
    stance: stanceOf(feeling),
    known: events.some(({ act }) => DIMENSIONS.some((d) => ACTS[act][d] !== 0)),
    lastContact: forgotten || !lastContact ? null : iso(now, lastContact[0]),
    forgotten,
  };
}

function view(seed: Seed, now: Date): PersonView {
  const events = eventsOf(seed, now);
  const forgotten = seed.forgottenDaysAgo !== undefined;
  return {
    ...row(seed, now),
    firstMet: iso(now, seed.firstMetDaysAgo),
    interactionCount: seed.interactionCount,
    byChannel: null,
    forgottenAt: forgotten ? iso(now, seed.forgottenDaysAgo ?? 0) : null,
    reflection:
      seed.reflection && !forgotten
        ? { at: iso(now, seed.reflection[0]), text: seed.reflection[1] }
        : null,
    interactions: events.map((event) => ({
      id: event.id,
      at: event.at,
      // Forgetting keeps when and what kind, nothing about where or what.
      channel: forgotten ? null : event.channel,
      // The owner never sees a private note.
      summary: forgotten || event.private ? '' : event.summary,
      act: event.act,
      importance: event.importance,
      private: event.private,
      moved: moved(event.act),
    })),
    series: feelingSeries(events, now),
  };
}

/**
 * How the stand-in computer answers: with the people, none (`empty`),
 * asleep, too old to answer (`outdated`), with no computer (`notyet`), with
 * the harness not serving the read (`notfound`, a 404), unreachable
 * (`unavailable`), or a failed request (`failed`).
 */
export type FixturePeopleMode =
  | 'ready'
  | 'empty'
  | 'asleep'
  | 'outdated'
  | 'notyet'
  | 'notfound'
  | 'unavailable'
  | 'failed';

const FAILED: ResultError<FetchWithTokenErrorCode>[] = [
  { code: 'SERVER_ERROR', message: 'The fixture refuses this read' },
];
const NOT_FOUND: ResultError<FetchWithTokenErrorCode>[] = [
  { code: 'NOT_FOUND', message: 'No such teammate' },
];

/** A harness client over the invented people, answering as `mode` says. */
export function fixturePeopleClient(
  mode: FixturePeopleMode
): HarnessPeopleClient {
  const now = new Date();
  const seeds = mode === 'empty' ? [] : SEEDS;
  const notReady = ():
    | Exclude<PeopleAnswer, { state: 'ready' }>
    | undefined => {
    if (mode === 'asleep') return { state: 'asleep' };
    if (mode === 'outdated')
      return { state: 'unavailable', reason: 'outdated' };
    if (mode === 'notyet')
      return { state: 'unavailable', reason: 'noComputer' };
    if (mode === 'unavailable')
      return { state: 'unavailable', reason: 'unreachable' };
    return undefined;
  };
  return {
    list: async () => {
      if (mode === 'failed') return err(FAILED);
      if (mode === 'notfound') return err(NOT_FOUND);
      const answer: PeopleAnswer = notReady() ?? {
        state: 'ready',
        asOf: now.toISOString(),
        people: seeds.map((seed) => row(seed, now)),
        unreadable: 0,
      };
      return ok(answer);
    },
    card: async (_agent, key) => {
      if (mode === 'failed') return err(FAILED);
      if (mode === 'notfound') return err(NOT_FOUND);
      const seed = seeds.find((each) => each.slug === key);
      const answer: PersonAnswer = notReady() ?? {
        state: 'ready',
        asOf: now.toISOString(),
        person: seed ? view(seed, now) : null,
      };
      return ok(answer);
    },
  };
}
