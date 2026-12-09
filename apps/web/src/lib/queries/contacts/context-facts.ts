import { emailToMacroId } from '@core/user/macroId';
import type { PeopleContextUpdate } from '@graphql-cache/people/generated';
import type { Link } from '@service-email/generated/schemas';
import { validate as validUuid } from 'uuid';
import type {
  DirectoryChannel,
  DirectoryParticipant,
} from '../channel/directory-core';
import { canonicalContactUserId } from './contact-user-id';

export type PersonFactPatch = Extract<
  PeopleContextUpdate['action'],
  { kind: 'patch' }
>['updates'][number];
export type PersonFacts = PersonFactPatch['facts'];
export const EMPTY_PERSON_FACTS: Readonly<PersonFacts> = {
  lastInteractionMs: null,
  directMessage: null,
  secondaryInbox: false,
};

export const MAX_SMALL_DM_PARTICIPANTS = 8;

/** Policy 5-8 hosts reject unknown fields on `PersonFacts`, so omit
 * `macroFrecencyMs` and `emailFrecencyMs` unless the host has confirmed
 * policy >= 9. */
export function stripPolicy9PersonFacts(facts: PersonFacts): PersonFacts {
  if (
    facts.macroFrecencyMs === undefined &&
    facts.emailFrecencyMs === undefined
  )
    return facts;
  return {
    lastInteractionMs: facts.lastInteractionMs,
    directMessage: facts.directMessage,
    secondaryInbox: facts.secondaryInbox,
  };
}
const UTF8 = new TextEncoder();

function timestamp(value: string | null | undefined): number | null {
  if (value == null) return null;
  const parsed = new Date(value).getTime();
  return Number.isSafeInteger(parsed) ? parsed : null;
}

export type ContextLatestMessage = {
  createdAt: string;
  updatedAt?: string;
  deletedAt?: string | null;
};

export type ContextChannel = Pick<
  DirectoryChannel,
  'id' | 'name' | 'channelType' | 'updatedAt' | 'viewedAt'
> & {
  participants: readonly Pick<DirectoryParticipant, 'userId'>[];
  botParticipants: readonly unknown[];
  latestMessage?: ContextLatestMessage | null;
};

function latestMessageTimestamp(channel: ContextChannel): number | null {
  const msg = channel.latestMessage;
  if (!msg || msg.deletedAt != null) return null;
  return timestamp(msg.createdAt) ?? timestamp(msg.updatedAt);
}

/** A command target is a one-to-one DM: the viewer and one other person. */
function commandTarget(
  channel: ContextChannel,
  viewer: string | undefined,
  messageMs: number | null
) {
  // A bot in the conversation makes it more than one-to-one.
  if (channel.botParticipants.length > 0) return;
  let other: string | undefined;
  for (const { userId } of channel.participants) {
    if (canonicalContactUserId(userId) === viewer) continue;
    if (other !== undefined) return;
    other = userId;
  }
  const userId =
    other === undefined ? undefined : canonicalContactUserId(other);
  if (!userId || !validUuid(channel.id)) return;
  const name = channel.name ?? '';
  if (UTF8.encode(name).length > 4096) return;
  const timestampMs =
    timestamp(channel.viewedAt) ??
    (messageMs !== null && messageMs > 0 ? messageMs : null) ??
    0;
  return { userId, directMessage: { id: channel.id, name, timestampMs } };
}

export type ContextEmailScore = {
  userId: string;
  frecencyMs: number;
};

function recordDmChannelFacts(
  result: Map<string, PersonFacts>,
  channel: ContextChannel,
  viewer: string | undefined
): void {
  if (channel.channelType !== 'direct_message') return;
  const messageMs = latestMessageTimestamp(channel);
  if (
    messageMs !== null &&
    channel.participants.length <= MAX_SMALL_DM_PARTICIPANTS
  ) {
    for (const person of channel.participants) {
      const peer = canonicalContactUserId(person.userId);
      if (!peer || peer === viewer) continue;
      const current = result.get(peer) ?? EMPTY_PERSON_FACTS;
      const lastInteractionMs =
        current.lastInteractionMs == null
          ? messageMs
          : Math.max(current.lastInteractionMs, messageMs);
      const macroFrecencyMs =
        lastInteractionMs > 0 ? lastInteractionMs : current.macroFrecencyMs;
      result.set(peer, {
        ...current,
        lastInteractionMs,
        ...(macroFrecencyMs !== undefined ? { macroFrecencyMs } : {}),
      });
    }
  }
  const target = commandTarget(channel, viewer, messageMs);
  if (!target) return;
  const commandFacts = result.get(target.userId) ?? EMPTY_PERSON_FACTS;
  const commandTime = target.directMessage.timestampMs;
  const previous = commandFacts.directMessage;
  if (
    previous &&
    (previous.timestampMs > commandTime ||
      (previous.timestampMs === commandTime && previous.id < channel.id))
  )
    return;
  result.set(target.userId, {
    ...commandFacts,
    directMessage: target.directMessage,
  });
}

function recordEmailScoreFacts(
  result: Map<string, PersonFacts>,
  emailScores: readonly ContextEmailScore[]
): void {
  for (const score of emailScores) {
    const peer = canonicalContactUserId(score.userId);
    const ms = Math.trunc(score.frecencyMs);
    if (!peer || !Number.isSafeInteger(ms) || ms <= 0) continue;
    const current = result.get(peer) ?? EMPTY_PERSON_FACTS;
    const best = Math.max(current.emailFrecencyMs ?? 0, ms);
    result.set(peer, {
      ...current,
      emailFrecencyMs: best,
    });
  }
}

/** Only channel/inbox metadata and bounded sent-mail scores, never a contact
 * directory or private contact-name catalog. The map is proportional to
 * existing DM peers/inboxes/top emailed recipients, not directory membership. */
export function buildContactContextFacts(input: {
  viewer: string;
  channels: readonly ContextChannel[];
  links: readonly Pick<Link, 'email_address' | 'is_primary'>[];
  emailScores?: readonly ContextEmailScore[];
}): ReadonlyMap<string, PersonFacts> {
  const result = new Map<string, PersonFacts>();
  const viewer = canonicalContactUserId(input.viewer);
  for (const channel of input.channels) {
    recordDmChannelFacts(result, channel, viewer);
  }
  for (const link of input.links) {
    if (link.is_primary) continue;
    const id = emailToMacroId(link.email_address.toLowerCase());
    const peer = id && canonicalContactUserId(id);
    if (peer)
      result.set(peer, {
        ...(result.get(peer) ?? EMPTY_PERSON_FACTS),
        secondaryInbox: true,
      });
  }
  if (input.emailScores) recordEmailScoreFacts(result, input.emailScores);
  return result;
}

export function equalPersonFacts(
  a: PersonFacts | undefined,
  b: PersonFacts | undefined
): boolean {
  return (
    a === b ||
    (!!a &&
      !!b &&
      a.lastInteractionMs === b.lastInteractionMs &&
      (a.macroFrecencyMs ?? null) === (b.macroFrecencyMs ?? null) &&
      (a.emailFrecencyMs ?? null) === (b.emailFrecencyMs ?? null) &&
      a.secondaryInbox === b.secondaryInbox &&
      a.directMessage?.id === b.directMessage?.id &&
      a.directMessage?.name === b.directMessage?.name &&
      a.directMessage?.timestampMs === b.directMessage?.timestampMs)
  );
}
