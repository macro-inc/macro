// The mined Email routines on a month set, offline: each person's month of
// mail goes through `scheduled_action`'s mining (its `mine_bench` example),
// which draws the routines their cards would offer, at each limits pair of a
// sweep, and draws them again from all but the last week to replay on that
// week. No stack and no model: it is free and repeatable, and scores what
// replay can: how often a routine agrees with what the person did, on the
// month it was drawn from and on a week it never saw; how often the person's
// streams key agrees with what it did; which needs of the routines key it
// meets; whether it names the person's own labels, senders and destinations;
// and how long drawing took. Catalog runs of the same people (`--catalog`)
// are read for the same measures where they have them.
//
// Received and sent mail carry no thread in a month persona: a thread here
// is the subject without its Re:/Fwd: prefixes, as a provider would thread a
// reply. Its tasks are none, so task routines aren't measured, and no
// message leaves the inbox, so archive routines aren't either.

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import type { Persona } from './personas';
import { CACHE, type RoutineRow } from './run';
import type { RunFile } from './score';

/** The sweep: the brief's starting point is 0.8 and 5. */
export const AGREEMENTS = [0.6, 0.7, 0.8, 0.9];
export const MIN_FIRES = [3, 5, 8, 12];
/** The last week is held out: rules drawn before it are replayed on it. */
const HELD_OUT_DAYS = 7;
const DAY_MS = 86_400_000;
/** Catalog routines that sort mail, answer it or make tasks of it: the Email cards. */
const EMAIL = 'email';

export type Limits = { agreement: number; minFires: number };

type Fired = { from: string; subject: string; at: string };
export type MinedRule = {
  kind: 'label' | 'archive' | 'reply' | 'forward' | 'task';
  title: string;
  reason: string;
  senders: string[];
  names: string[];
  knobs: Record<string, unknown>;
  fires: number;
  agreed: number;
  examples: { subject: string; from: string; at: string }[];
  fired: Fired[];
};
type Heldout = {
  kind: string;
  title: string;
  senders: string[];
  trainFires: number;
  trainAgreed: number;
  testFires: number;
  testAgreed: number;
};
export type MineOutput = {
  person: string;
  limits: Limits;
  observed: number;
  days: number;
  micros: number;
  rules: MinedRule[];
  heldout: Heldout[];
};

type BenchMessage = {
  inbox: string;
  thread: string;
  from: { name: string | null; address: string };
  to: string[];
  subject: string;
  labels: string[];
  at: string;
};

/** A subject as its thread: without its reply and forward prefixes, in lower case. */
export const threadOf = (subject: string) =>
  subject
    .replace(/^(\s*(re|fwd?|aw|wg|sv|tr)\s*(\[\d+\])?\s*:\s*)+/i, '')
    .trim()
    .toLowerCase();

/** A month persona's received and sent mail as the mining reads it. */
export function mailOf(persona: Persona): BenchMessage[] {
  const owner = persona.inbox.owner.email;
  return [...persona.inbox.messages, ...(persona.inbox.sent ?? [])].map(
    (message) => ({
      inbox: owner,
      thread: threadOf(message.subject),
      from: { name: message.from.name || null, address: message.from.email },
      to: [...message.to, ...message.cc],
      subject: message.subject,
      labels: message.labels,
      at: new Date(message.date).toISOString(),
    })
  );
}

const key = (from: string, subject: string, at: string) =>
  `${from.toLowerCase()}\n${subject}\n${Date.parse(at)}`;

/** Each received message's stream, by sender, subject and time. */
const streamOf = (persona: Persona) =>
  new Map(
    persona.inbox.messages
      .filter((message) => message.stream)
      .map((message) => [
        key(message.from.email, message.subject, message.date),
        message.stream!,
      ])
  );

/**
 * Whether the streams key says the person does what `rule` does to mail of
 * `stream`: answers it (a reply rule), forwards it to the rule's address,
 * files it under the rule's label, or leaves it alone (archive). Undefined
 * where the key doesn't say (a key written without `does`).
 */
export function keyAgrees(
  rule: Pick<MinedRule, 'kind' | 'knobs'>,
  stream: Persona['streamsTruth'] extends infer T
    ? T extends { streams: (infer S)[] }
      ? S
      : never
    : never
): boolean | undefined {
  switch (rule.kind) {
    case 'label':
      return stream.labels.includes(String(rule.knobs.label));
    case 'reply':
      return stream.does === undefined ? undefined : stream.does === 'answers';
    case 'forward':
      return stream.does === undefined
        ? undefined
        : stream.does === 'forwards' &&
            (stream.to ?? [])
              .map((to) => to.toLowerCase())
              .includes(String(rule.knobs.forwardTo).toLowerCase());
    case 'archive':
      return stream.does === undefined
        ? undefined
        : stream.does === 'leaves' || stream.does === 'nothing';
    case 'task':
      return undefined;
  }
}

/** The catalog routines that meet a need on their own, by what a mined routine does. */
const NEED_KINDS: Record<string, MinedRule['kind'][]> = {
  inbox: ['label'],
  email_tags: ['label'],
  reply_drafts: ['reply'],
  needs_reply: ['reply'],
  archive_noise: ['archive'],
  newsletters: ['archive'],
  email_tasks: ['task'],
};

/** The share of a rule's fires a need must hold, and the key must agree on, to meet it. */
const MEETS = 0.5;

export type RuleScore = {
  fires: number;
  keyed: number;
  keyAgreed: number;
  needs: string[];
};

/** How the streams key judges `rule`'s fires, and the needs of the routines key it meets. */
export function scoreRule(rule: MinedRule, persona: Persona): RuleScore {
  const streams = new Map(
    (persona.streamsTruth?.streams ?? []).map((stream) => [stream.id, stream])
  );
  const of = streamOf(persona);
  const fired = rule.fired.map((fire) =>
    streams.get(of.get(key(fire.from, fire.subject, fire.at)) ?? '')
  );
  const judged = fired.flatMap((stream) => {
    const agrees = stream && keyAgrees(rule, stream);
    return agrees === undefined ? [] : [{ stream: stream!.id, agrees }];
  });
  const needs = (persona.routinesTruth?.needs ?? []).filter((need) => {
    const kinds = need.catalog.flatMap((catalog) => NEED_KINDS[catalog] ?? []);
    // A need only a drafted routine meets takes a reply or forward rule on its streams; a catalog one, the kinds that catalog routine is.
    if (!(kinds.length ? kinds : ['reply', 'forward']).includes(rule.kind))
      return false;
    const inNeed = judged.filter((fire) => need.streams?.includes(fire.stream));
    return (
      rule.fires > 0 &&
      inNeed.length >= MEETS * rule.fires &&
      inNeed.filter((fire) => fire.agrees).length >= MEETS * inNeed.length
    );
  });
  return {
    fires: rule.fires,
    keyed: judged.length,
    keyAgreed: judged.filter((fire) => fire.agrees).length,
    needs: needs.map((need) => need.id),
  };
}

/** The person's own labels, senders (address and domain) and the addresses they write to: what a specific routine names. */
export function ownTerms(persona: Persona): Set<string> {
  const terms = new Set<string>();
  const owner = persona.inbox.owner.email.toLowerCase();
  for (const message of persona.inbox.messages) {
    for (const label of message.labels)
      if (!/^[A-Z_]+$/.test(label)) terms.add(label.toLowerCase());
    const from = message.from.email.toLowerCase();
    terms.add(from);
    terms.add(from.split('@')[1]);
  }
  for (const message of persona.inbox.sent ?? [])
    for (const to of [...message.to, ...message.cc])
      if (to.toLowerCase() !== owner) terms.add(to.toLowerCase());
  terms.delete(owner);
  terms.delete(owner.split('@')[1]);
  return terms;
}

const strings = (value: unknown): string[] => {
  if (typeof value === 'string') return [value];
  if (Array.isArray(value)) return value.flatMap(strings);
  if (value && typeof value === 'object')
    return Object.values(value).flatMap(strings);
  return [];
};

/** Whether a routine's values (its knobs, and a drafted routine's program) name one of the person's own terms. */
export function namesOwn(values: unknown, terms: Set<string>): boolean {
  const text = strings(values).join('\n').toLowerCase();
  for (const term of terms) {
    // Labels and addresses as whole values or quoted in code and prose; a term under four letters names nothing.
    if (term.length >= 4 && text.includes(term)) return true;
  }
  return false;
}

/** A card as another person's would read: its catalog routine and values, or a drafted routine's name. */
export const signature = (kind: string, values: unknown) =>
  `${kind}\n${JSON.stringify(values)}`;

export type CatalogCard = {
  person: string;
  attempt: string;
  kind: string;
  values: unknown;
  named: boolean;
  signature: string;
  meets: string[];
};
export type CatalogAttempt = {
  person: string;
  attempt: string;
  firstMs?: number;
  usd: number;
  cards: CatalogCard[];
};

/** The Email cards of a catalog run's attempts at `people`. */
export function catalogCards(
  run: RunFile,
  people: Persona[]
): CatalogAttempt[] {
  const byName = new Map(people.map((persona) => [persona.name, persona]));
  return run.attempts.flatMap((attempt) => {
    const persona = byName.get(attempt.persona);
    if (!persona || attempt.benchError || attempt.generation.buildFailed)
      return [];
    const terms = ownTerms(persona);
    const id = `${run.label}/${attempt.persona}/s${attempt.seat ?? 1}/${attempt.rep}`;
    const routines = attempt.generation.routines;
    const cards = routines.flatMap((row: RoutineRow, index) => {
      if (!row.surfaces.includes(EMAIL)) return [];
      const kind = row.catalog_key ?? 'drafted';
      const values = row.catalog_key ? row.knob_values : row.routine;
      return [
        {
          person: attempt.persona,
          attempt: id,
          kind,
          values,
          named: namesOwn(values, terms),
          signature: signature(
            kind,
            row.catalog_key ? row.knob_values : (row.routine?.name ?? row.id)
          ),
          meets: attempt.routineMarks?.[index]?.meets ?? [],
        },
      ];
    });
    return [
      {
        person: attempt.persona,
        attempt: id,
        firstMs: attempt.generation.firstMs,
        usd: attempt.generation.cost.usd,
        cards,
      },
    ];
  });
}

/** Cards no other person's cards read the same as. */
export function unique<T extends { person: string; signature: string }>(
  cards: T[]
): T[] {
  const people = new Map<string, Set<string>>();
  for (const card of cards)
    people.set(
      card.signature,
      (people.get(card.signature) ?? new Set()).add(card.person)
    );
  return cards.filter((card) => people.get(card.signature)!.size === 1);
}

const repo = join(import.meta.dir, '../../..');

/** Draws each person's routines at each limits pair, through the Rust example. */
function draw(people: Persona[], limits: Limits[]): MineOutput[] {
  const input = {
    limits,
    people: people.map((persona) => {
      const messages = mailOf(persona);
      const newest = Math.max(
        ...messages.map((message) => Date.parse(message.at))
      );
      // Read a minute after the newest mail, as a run would: the last day's mail hasn't settled.
      const now = newest + 60_000;
      return {
        id: persona.name,
        owner: `macro|${persona.inbox.owner.email}`,
        messages,
        now: new Date(now).toISOString(),
        split: new Date(now - HELD_OUT_DAYS * DAY_MS).toISOString(),
      };
    }),
  };
  const run = Bun.spawnSync(
    ['cargo', 'run', '-q', '-p', 'scheduled_action', '--example', 'mine_bench'],
    {
      cwd: repo,
      stdin: Buffer.from(JSON.stringify(input)),
      env: { ...process.env, SQLX_OFFLINE: 'true' },
      stderr: 'inherit',
    }
  );
  if (!run.success) throw new Error(`mine_bench failed (exit ${run.exitCode})`);
  return JSON.parse(run.stdout.toString()) as MineOutput[];
}

const pct = (part: number, whole: number) =>
  whole ? `${Math.round((100 * part) / whole)}%` : '–';
const median = (values: number[]) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : NaN;
};

export type LimitsSummary = Limits & {
  people: number;
  withCards: number;
  cards: number;
  agreed: number;
  fires: number;
  testAgreed: number;
  testFires: number;
  trainRules: number;
  silentInTest: number;
  keyed: number;
  keyAgreed: number;
  needs: number;
  needsMet: number;
  named: number;
  unique: number;
  medianMs: number;
};

/** The sweep's measures at each limits pair. */
export function summarize(
  outputs: MineOutput[],
  people: Persona[]
): LimitsSummary[] {
  const byName = new Map(people.map((persona) => [persona.name, persona]));
  const groups = Object.groupBy(
    outputs,
    (output) => `${output.limits.agreement}/${output.limits.minFires}`
  );
  return Object.values(groups).map((group) => {
    const rows = group!;
    const scored = rows.flatMap((output) =>
      output.rules.map((rule) => ({
        output,
        rule,
        score: scoreRule(rule, byName.get(output.person)!),
      }))
    );
    const cards = rows.flatMap((output) =>
      output.rules.map((rule) => ({
        person: output.person,
        signature: signature(rule.kind, rule.knobs),
      }))
    );
    const needs = rows.reduce(
      (sum, output) =>
        sum + (byName.get(output.person)!.routinesTruth?.needs.length ?? 0),
      0
    );
    const met = new Set(
      scored.flatMap(({ output, score }) =>
        score.needs.map((need) => `${output.person}/${need}`)
      )
    );
    const heldout = rows.flatMap((output) => output.heldout);
    return {
      ...rows[0].limits,
      people: rows.length,
      withCards: rows.filter((output) => output.rules.length).length,
      cards: cards.length,
      agreed: scored.reduce((sum, { rule }) => sum + rule.agreed, 0),
      fires: scored.reduce((sum, { rule }) => sum + rule.fires, 0),
      testAgreed: heldout.reduce((sum, rule) => sum + rule.testAgreed, 0),
      testFires: heldout.reduce((sum, rule) => sum + rule.testFires, 0),
      trainRules: heldout.length,
      silentInTest: heldout.filter((rule) => rule.testFires === 0).length,
      keyed: scored.reduce((sum, { score }) => sum + score.keyed, 0),
      keyAgreed: scored.reduce((sum, { score }) => sum + score.keyAgreed, 0),
      needs,
      needsMet: met.size,
      named: scored.filter(({ output, rule }) =>
        namesOwn(rule.knobs, ownTerms(byName.get(output.person)!))
      ).length,
      unique: unique(cards).length,
      medianMs: median(rows.map((output) => output.micros / 1000)),
    };
  });
}

export function catalogSummary(attempts: CatalogAttempt[], people: Persona[]) {
  const cards = attempts.flatMap((attempt) => attempt.cards);
  const needs = new Map(
    people.map((persona) => [
      persona.name,
      persona.routinesTruth?.needs.length ?? 0,
    ])
  );
  const met = attempts.reduce(
    (sum, attempt) =>
      sum + new Set(attempt.cards.flatMap((card) => card.meets)).size,
    0
  );
  const asked = attempts.reduce(
    (sum, attempt) => sum + (needs.get(attempt.person) ?? 0),
    0
  );
  return {
    attempts: attempts.length,
    cards: cards.length,
    catalogPicks: cards.filter((card) => card.kind !== 'drafted').length,
    named: cards.filter((card) => card.named).length,
    unique: unique(cards).length,
    needsMet: met,
    needs: asked,
    medianFirstMs: median(
      attempts.flatMap((attempt) =>
        attempt.firstMs === undefined ? [] : [attempt.firstMs]
      )
    ),
    medianUsd: median(attempts.map((attempt) => attempt.usd)),
  };
}

export function sweepLines(rows: LimitsSummary[]): string[] {
  return [
    'agree  fires  people w/cards  cards  agreement  held-out week  silent  key agrees  needs met  named  unique  ms',
    ...rows.map((row) =>
      [
        `${row.agreement}`.padEnd(6),
        `${row.minFires}`.padEnd(6),
        `${row.withCards}/${row.people}`.padEnd(15),
        `${row.cards}`.padEnd(6),
        `${pct(row.agreed, row.fires)} (${row.agreed}/${row.fires})`.padEnd(11),
        `${pct(row.testAgreed, row.testFires)} (${row.testAgreed}/${row.testFires})`.padEnd(
          14
        ),
        `${row.silentInTest}/${row.trainRules}`.padEnd(7),
        pct(row.keyAgreed, row.keyed).padEnd(11),
        `${row.needsMet}/${row.needs}`.padEnd(10),
        pct(row.named, row.cards).padEnd(6),
        pct(row.unique, row.cards).padEnd(7),
        row.medianMs.toFixed(1),
      ].join(' ')
    ),
  ];
}

/** `bench.ts mine`: the sweep on a month set, against catalog runs of it, written beside the other runs. */
export function runMine(
  people: Persona[],
  opts: { set: string; label: string; catalog: RunFile[] }
) {
  const limits = AGREEMENTS.flatMap((agreement) =>
    MIN_FIRES.map((minFires) => ({ agreement, minFires }))
  );
  const outputs = draw(people, limits);
  const sweep = summarize(outputs, people);
  const catalog = opts.catalog.length
    ? catalogSummary(
        opts.catalog.flatMap((run) => catalogCards(run, people)),
        people
      )
    : undefined;
  const dir = join(
    CACHE,
    'runs',
    `mine-${opts.label}-${opts.set}-${new Date().toISOString().replaceAll(/[:.]/g, '-')}`
  );
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, 'mine.json'),
    `${JSON.stringify({ set: opts.set, label: opts.label, sweep, catalog, outputs }, null, 1)}\n`
  );
  console.log(sweepLines(sweep).join('\n'));
  if (catalog) console.log(`\ncatalog: ${JSON.stringify(catalog)}`);
  console.log(`\n${join(dir, 'mine.json')}`);
}
