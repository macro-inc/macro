import { err, ok, Result } from 'neverthrow';
import { z } from 'zod';
import type { EmailRuleSet } from './email-policy';

type EmailRule = EmailRuleSet['include'][number];
type RuleKind = EmailRule['kind'];
/** Rule kinds that name a record by id, which the app looks up by name. */
export type RecordRuleKind = 'contact' | 'company' | 'thread';

const RULE_KINDS = [
  'thread',
  'address',
  'contact',
  'domain',
  'company',
] as const;

/** At most this many names are looked up for one request. */
export const MAX_RULE_LOOKUPS = 20;
/**
 * Of those, at most this many people by name: a name search reads every
 * contact on the team, while an address is an indexed lookup.
 */
export const MAX_PERSON_NAME_LOOKUPS = 5;

/** A person named by an email address, found by that address alone. */
export function isEmailAddress(value: string) {
  return value.includes('@');
}

const RuleReference = z.strictObject({
  kind: z.enum(RULE_KINDS),
  value: z.string(),
});
type RuleReference = z.infer<typeof RuleReference>;

/**
 * The model's answer: the changes to make, never the whole list, so it can't
 * drop a rule by accident, and record references by name, never by an id it
 * didn't copy from the current rules.
 */
const RuleRewriteReply = z.strictObject({
  remove_all: z.boolean(),
  remove: z.array(RuleReference),
  add: z.array(RuleReference),
  unresolved: z.string(),
});
export type RuleRewriteReply = z.infer<typeof RuleRewriteReply>;

export function parseRuleRewriteReply(
  result: unknown
): RuleRewriteReply | undefined {
  const parsed = RuleRewriteReply.safeParse(result);
  return parsed.success ? parsed.data : undefined;
}

export function ruleRewriteOutputSchema() {
  const { $schema: _, ...schema } = z.toJSONSchema(RuleRewriteReply, {
    target: 'draft-07',
    unrepresentable: 'throw',
  });
  return { name: 'sharing_rule_changes', schema };
}

const EmailRuleSetSchema = z.strictObject({
  schema_version: z.number(),
  include: z.array(
    z.discriminatedUnion('kind', [
      z.strictObject({ kind: z.literal('thread'), thread_id: z.string() }),
      z.strictObject({ kind: z.literal('address'), address: z.string() }),
      z.strictObject({ kind: z.literal('contact'), contact_id: z.string() }),
      z.strictObject({ kind: z.literal('domain'), domain: z.string() }),
      z.strictObject({ kind: z.literal('company'), company_id: z.string() }),
    ])
  ),
});

const parseJson = Result.fromThrowable((json: string): unknown =>
  JSON.parse(json)
);

/** The editor's text as rules, or nothing when it isn't a rule set. */
export function parseEmailRuleSet(json: string): EmailRuleSet | undefined {
  const read = parseJson(json);
  if (read.isErr()) return undefined;
  const parsed = EmailRuleSetSchema.safeParse(read.value);
  return parsed.success ? parsed.data : undefined;
}

export const RULE_REWRITE_INSTRUCTIONS = [
  'You change a person’s CRM email sharing rules to do what they ask. The rules choose which threads in one of their mailboxes are shared with their team’s CRM: a thread is shared when any rule matches it.',
  '',
  'Rule kinds and the value each takes:',
  '- domain: every thread with someone at this company domain or its subdomains. Value: the domain, e.g. acme.com. Never a personal email provider (gmail.com, outlook.com) or a public suffix.',
  '- address: every thread with this one email address. Value: the address.',
  '- contact: every thread with any address of one person in CRM. Value: their email address when the request gives one, else their name, or the contact_id of a contact rule in the current rules.',
  '- company: every thread with the current domains of one company in CRM. Value: its name or domain, or the company_id of a company rule in the current rules.',
  '- thread: one thread in that mailbox. Value: a Mail search that finds only that thread (from:, to:, subject: and words in it), or the thread_id of a thread rule in the current rules.',
  '',
  'Answer with the changes, not the whole list:',
  '- remove: rules to take out. Name a rule by its id or value, or name the person, company, domain or address it shares.',
  '- add: rules to add.',
  '- remove_all: true only when they ask to start over or to share only what they name; then add holds everything to keep.',
  '',
  'Rules:',
  '- Never invent ids. Copy an id only from the current rules; otherwise write the name, address, domain or search, and the app looks it up.',
  '- For an email address use an address rule, and for a domain a domain rule, unless they ask for the person or company in CRM.',
  '- "Stop sharing" or "don’t share" something means removing the rules that share it, including address rules at a domain they name.',
  '- Rules only include email. When they ask to share everything except something, or to block or hide something, change nothing and say so in "unresolved".',
  '- "unresolved": one short sentence to the person naming what you couldn’t do and why, in their language. An empty string when everything was done. If the request isn’t about these rules, change nothing and explain in "unresolved".',
].join('\n');

export function ruleRewritePrompt(instruction: string, rules: EmailRuleSet) {
  return [
    'Current rules:',
    JSON.stringify(rules.include),
    '',
    'Request:',
    instruction.trim(),
  ].join('\n');
}

/** A record a lookup found, and the name to tell matches apart by. */
export type RuleRecord = { id: string; name?: string };

/** Records matching a name, address, domain or search. */
export type RecordLookup = (
  kind: RecordRuleKind,
  value: string
) => Promise<Result<RuleRecord[], 'failed'>>;

export type RuleRewriteError =
  | { kind: 'unavailable' }
  | { kind: 'usage_limit' }
  | { kind: 'unreadable' }
  | { kind: 'invalid_draft' }
  | { kind: 'unresolved'; message: string }
  | { kind: 'not_found'; rule: RecordRuleKind; value: string }
  | { kind: 'ambiguous'; rule: RecordRuleKind; value: string }
  | { kind: 'too_many' }
  | { kind: 'too_many_people' }
  | { kind: 'unchanged' }
  | { kind: 'invalid'; message: string }
  | { kind: 'stale' };

function isRecordKind(kind: RuleKind): kind is RecordRuleKind {
  return kind === 'contact' || kind === 'company' || kind === 'thread';
}

function recordId(rule: EmailRule): string | undefined {
  if (rule.kind === 'contact') return rule.contact_id;
  if (rule.kind === 'company') return rule.company_id;
  if (rule.kind === 'thread') return rule.thread_id;
  return undefined;
}

function ruleKey(rule: EmailRule): string {
  if (rule.kind === 'domain') return `domain:${rule.domain.toLowerCase()}`;
  if (rule.kind === 'address') return `address:${rule.address.toLowerCase()}`;
  return `${rule.kind}:${recordId(rule)?.toLowerCase()}`;
}

function recordRule(kind: RecordRuleKind, id: string): EmailRule {
  if (kind === 'contact') return { kind, contact_id: id };
  if (kind === 'company') return { kind, company_id: id };
  return { kind, thread_id: id };
}

function plainRule(reference: RuleReference): EmailRule | undefined {
  const value = reference.value.trim().toLowerCase();
  if (reference.kind === 'domain')
    return { kind: 'domain', domain: value.replace(/^@/, '') };
  if (reference.kind === 'address') return { kind: 'address', address: value };
  return undefined;
}

const sameText = (a: string | undefined, b: string) =>
  a !== undefined && a.trim().toLowerCase() === b.trim().toLowerCase();

const words = (text: string) =>
  text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];

/**
 * Whether `name` contains every word of `value` as a whole word, so "Dan" names
 * "Dan Reyes" but not "Jordan Danforth". Name searches match any substring.
 */
export function namesMatch(name: string | undefined, value: string): boolean {
  if (!name) return false;
  const named = new Set(words(name));
  const asked = words(value);
  return asked.length > 0 && asked.every((word) => named.has(word));
}

/**
 * One record for `value` among `records`, else why not. Several matches are
 * narrowed to the one whose name is exactly the value, never guessed between.
 * A person or company is narrowed only by a full name (two words or more):
 * "Alice" alone stays ambiguous even when one person is named just "Alice",
 * since the rules show only the record id.
 */
function pickRecord(
  kind: RecordRuleKind,
  value: string,
  records: RuleRecord[]
): Result<string, RuleRewriteError> {
  const unique = records.filter(
    (record, index) => records.findIndex((r) => r.id === record.id) === index
  );
  if (unique.length === 0) return err({ kind: 'not_found', rule: kind, value });
  if (unique.length === 1) return ok(unique[0].id);
  if (kind !== 'thread' && value.trim().split(/\s+/).length < 2)
    return err({ kind: 'ambiguous', rule: kind, value });
  const exact = unique.filter((record) => sameText(record.name, value));
  if (exact.length === 1) return ok(exact[0].id);
  return err({ kind: 'ambiguous', rule: kind, value });
}

/**
 * Applies the model's changes to `current`: removals first, then additions.
 * Record references are copied ids from `current` or looked up, and a lookup
 * must find exactly one record. Removing a record the rules don't share is not
 * an error; naming one that doesn't exist is.
 */
export async function applyRuleRewrite(
  current: EmailRuleSet,
  reply: RuleRewriteReply,
  lookup: RecordLookup
): Promise<Result<EmailRuleSet, RuleRewriteError>> {
  const unresolved = reply.unresolved.trim();
  if (unresolved) return err({ kind: 'unresolved', message: unresolved });

  const currentIds = (kind: RecordRuleKind) =>
    current.include.flatMap((rule) =>
      rule.kind === kind ? [recordId(rule) ?? ''] : []
    );
  const copiedId = (kind: RecordRuleKind, value: string) =>
    currentIds(kind).find((id) => sameText(id, value));
  // Starting over keeps nothing, so there is nothing to remove.
  const removals = reply.remove_all ? [] : reply.remove;
  const lookups = [
    ...removals.filter(
      (reference) =>
        isRecordKind(reference.kind) && currentIds(reference.kind).length > 0
    ),
    ...reply.add,
  ].filter(
    (reference) =>
      isRecordKind(reference.kind) && !copiedId(reference.kind, reference.value)
  );
  if (lookups.length > MAX_RULE_LOOKUPS) return err({ kind: 'too_many' });
  const personNames = lookups.filter(
    (reference) =>
      reference.kind === 'contact' && !isEmailAddress(reference.value)
  );
  if (personNames.length > MAX_PERSON_NAME_LOOKUPS)
    return err({ kind: 'too_many_people' });

  const removedKeys = new Set<string>();
  for (const reference of removals) {
    const kind = reference.kind;
    if (!isRecordKind(kind)) {
      const rule = plainRule(reference);
      if (rule) removedKeys.add(ruleKey(rule));
      continue;
    }
    const copied = copiedId(kind, reference.value);
    if (copied) {
      removedKeys.add(ruleKey(recordRule(kind, copied)));
      continue;
    }
    const shared = currentIds(kind);
    if (shared.length === 0) continue;
    const found = await lookup(kind, reference.value.trim());
    if (found.isErr()) return err({ kind: 'unavailable' });
    if (found.value.length === 0)
      return err({ kind: 'not_found', rule: kind, value: reference.value });
    const matches = found.value.filter((record) =>
      shared.some((id) => sameText(id, record.id))
    );
    if (matches.length === 0) continue;
    const picked = pickRecord(kind, reference.value, matches);
    if (picked.isErr()) return err(picked.error);
    removedKeys.add(ruleKey(recordRule(kind, picked.value)));
  }

  const added: EmailRule[] = [];
  for (const reference of reply.add) {
    const kind = reference.kind;
    if (!isRecordKind(kind)) {
      const rule = plainRule(reference);
      if (rule) added.push(rule);
      continue;
    }
    const copied = copiedId(kind, reference.value);
    if (copied) {
      added.push(recordRule(kind, copied));
      continue;
    }
    const found = await lookup(kind, reference.value.trim());
    if (found.isErr()) return err({ kind: 'unavailable' });
    const picked = pickRecord(kind, reference.value, found.value);
    if (picked.isErr()) return err(picked.error);
    added.push(recordRule(kind, picked.value));
  }

  const kept = reply.remove_all
    ? []
    : current.include.filter((rule) => !removedKeys.has(ruleKey(rule)));
  const include = [...kept, ...added].filter(
    (rule, index, all) =>
      all.findIndex((other) => ruleKey(other) === ruleKey(rule)) === index
  );
  const before = new Set(current.include.map(ruleKey));
  const unchanged =
    include.length === before.size &&
    include.every((rule) => before.has(ruleKey(rule)));
  if (unchanged) return err({ kind: 'unchanged' });
  return ok({ schema_version: current.schema_version, include });
}
