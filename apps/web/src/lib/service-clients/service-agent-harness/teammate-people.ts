import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { ResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { err, ok, type Result } from 'neverthrow';
import { z } from 'zod';

/**
 * Who an agent teammate knows, as the harness reads it from the teammate's
 * own computer for its owner (`GET /teammates/{agent}/people[/{key}]`,
 * crates/team_agents `people_router`). Hand-written until those routes are
 * in the harness spec; then this moves to the generated client.
 *
 * Only what the People pane reads is checked, and every open set stays a
 * string (`act`, `channel`, an unavailable `reason`): a newer harness can
 * send one this build doesn't know, and the reader decides what it shows.
 */

const feeling = z.object({
  like: z.number(),
  trust: z.number(),
  respect: z.number(),
});

const personRow = z.object({
  /** Opaque: a hash of the person's id, safe in a URL. */
  key: z.string(),
  /** `macro|…`. */
  userId: z.string(),
  name: z.string(),
  feeling,
  known: z.boolean(),
  lastContact: z.string().nullable(),
  forgotten: z.boolean(),
});

const personView = personRow.extend({
  firstMet: z.string().nullable(),
  interactionCount: z.number().nullable(),
  forgottenAt: z.string().nullable(),
  reflection: z.object({ at: z.string(), text: z.string() }).nullable(),
  /** The notable events, newest first; the harness keeps no other log. */
  interactions: z.array(
    z.object({
      id: z.string(),
      at: z.string(),
      /** Null on events recorded before channels were. */
      channel: z.string().nullable(),
      /** Empty once forgotten, and for a private event. */
      summary: z.string(),
      act: z.string(),
      private: z.boolean(),
      moved: feeling,
    })
  ),
  series: z.array(feeling.extend({ at: z.string() })),
});

/** The computer can't answer: asleep (never woken for this) or not at all. */
const notReady = [
  z.object({ state: z.literal('asleep') }),
  z.object({ state: z.literal('unavailable'), reason: z.string() }),
] as const;

const peopleAnswer = z.discriminatedUnion('state', [
  z.object({
    state: z.literal('ready'),
    asOf: z.string(),
    people: z.array(personRow),
    /** Records on the computer that didn't parse, skipped. */
    unreadable: z.number(),
  }),
  ...notReady,
]);

const personAnswer = z.discriminatedUnion('state', [
  z.object({
    state: z.literal('ready'),
    asOf: z.string(),
    /** Null when the teammate has no record of them. */
    person: personView.nullable(),
  }),
  ...notReady,
]);

export type TeammatePeopleAnswer = z.infer<typeof peopleAnswer>;
export type TeammatePersonAnswer = z.infer<typeof personAnswer>;
export type TeammatePersonRow = z.infer<typeof personRow>;
export type TeammatePersonView = z.infer<typeof personView>;

export type TeammatePeopleErrorCode = BaseFetchErrorCode | 'INVALID_RESPONSE';
export type TeammatePeopleResult<T> = Result<
  T,
  ResultError<TeammatePeopleErrorCode>[]
>;

const base = (agentUserId: string) =>
  `${SERVER_HOSTS['agent-harness']}/teammates/${encodeURIComponent(agentUserId)}/people`;

async function read<T>(
  url: string,
  schema: z.ZodType<T>
): Promise<TeammatePeopleResult<T>> {
  const response = await fetchWithToken<Record<string, unknown>>(url);
  if (response.isErr()) return err(response.error);
  const decoded = schema.safeParse(response.value);
  if (!decoded.success)
    return err([
      {
        code: 'INVALID_RESPONSE',
        message: 'The harness answered with an unexpected shape',
      },
    ]);
  return ok(decoded.data);
}

export const teammatePeopleClient = {
  /** Everyone the teammate knows. 404 for anyone but its owner. */
  list: (agentUserId: string) => read(base(agentUserId), peopleAnswer),
  /** One person, by the row's opaque `key`. */
  card: (agentUserId: string, personKey: string) =>
    read(`${base(agentUserId)}/${encodeURIComponent(personKey)}`, personAnswer),
};

export type TeammatePeopleClient = typeof teammatePeopleClient;
