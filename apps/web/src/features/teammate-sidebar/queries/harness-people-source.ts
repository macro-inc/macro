import type { ResultError } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { recordAgentTelemetryId } from '@queries/team-agents/telemetry-id';
import {
  type TeammatePeopleAnswer,
  type TeammatePeopleClient,
  type TeammatePeopleResult,
  type TeammatePersonAnswer,
  type TeammatePersonRow,
  type TeammatePersonView,
  teammatePeopleClient,
} from '@service-agent-harness/teammate-people';
import { err, ok } from 'neverthrow';
import { match } from 'ts-pattern';
import type {
  PeopleRead,
  PeopleReadResult,
  PeopleSource,
  PersonCard,
  PersonInteraction,
} from '../context/people-source';
import {
  type PersonSummary,
  parseAct,
  parseChannel,
  statusOf,
} from '../core/people';

/**
 * The People pane's source in the app: the harness reads the teammate's own
 * computer for its owner (`teammatePeopleClient`), and this maps its answer
 * onto the pane's model. Nothing is kept beyond the query cache in memory.
 */

const MACRO_PREFIX = 'macro|';

function toPersonSummary(row: TeammatePersonRow): PersonSummary {
  return {
    id: row.key,
    name: row.name,
    handle: row.userId.startsWith(MACRO_PREFIX)
      ? row.userId.slice(MACRO_PREFIX.length)
      : row.userId,
    feeling: row.feeling,
    known: row.known,
    status: statusOf(row.feeling, row.known),
    lastContact: row.lastContact ?? undefined,
    forgotten: row.forgotten,
  };
}

function toInteraction(
  event: TeammatePersonView['interactions'][number]
): PersonInteraction {
  return {
    id: event.id,
    at: event.at,
    channel: parseChannel(event.channel),
    summary: event.summary,
    act: parseAct(event.act),
    moved: event.moved,
    private: event.private,
  };
}

function toPersonCard(view: TeammatePersonView): PersonCard {
  return {
    ...toPersonSummary(view),
    firstMet: view.firstMet ?? undefined,
    interactionCount: view.interactionCount ?? undefined,
    forgottenAt: view.forgottenAt ?? undefined,
    reflection: view.reflection ?? undefined,
    interactions: view.interactions.map(toInteraction),
    series: view.series,
  };
}

/** Why the computer can't answer, from the harness's open `reason`. */
function unavailableRead(reason: string): PeopleRead<never> {
  return (
    match(reason)
      .returnType<PeopleRead<never>>()
      .with('outdated', () => ({ state: 'outdated' }))
      // Trying again changes nothing until it has a computer that runs.
      .with('noComputer', 'agentStopped', () => ({ state: 'notYet' }))
      .otherwise(() => ({ state: 'unavailable' }))
  );
}

/** A computer that can't answer, in the pane's words: asleep, outdated, or not at all. */
function notReady(
  answer: Exclude<TeammatePeopleAnswer, { state: 'ready' }>
): PeopleRead<never> {
  return match(answer)
    .returnType<PeopleRead<never>>()
    .with({ state: 'asleep' }, () => ({ state: 'asleep' }))
    .with({ state: 'unavailable' }, ({ reason }) => unavailableRead(reason))
    .exhaustive(() => ({ state: 'unavailable' }));
}

function toPeopleRead(
  answer: TeammatePeopleAnswer
): PeopleRead<readonly PersonSummary[]> {
  if (answer.state !== 'ready') return notReady(answer);
  return { state: 'ready', value: answer.people.map(toPersonSummary) };
}

function toPersonRead(
  answer: TeammatePersonAnswer
): PeopleRead<PersonCard | null> {
  if (answer.state !== 'ready') return notReady(answer);
  return {
    state: 'ready',
    value: answer.person ? toPersonCard(answer.person) : null,
  };
}

/** Ids, states and counts only: never a name, note or user id. */
function recordAnswer(
  span: Span,
  answer: TeammatePeopleAnswer | TeammatePersonAnswer
) {
  span.setAttr('teammate.people.state', answer.state);
  if (answer.state === 'unavailable')
    span.setAttr('teammate.people.reason', answer.reason);
  if (answer.state !== 'ready') return;
  if ('people' in answer) {
    span.setAttr('people.count', answer.people.length);
    span.setAttr('people.unreadable', answer.unreadable);
  } else {
    span.setAttr('people.found', answer.person !== null);
    span.setAttr(
      'people.interactions',
      answer.person?.interactions.length ?? 0
    );
  }
}

function recordFailure(span: Span, errors: ResultError<string>[]) {
  span.setAttr('teammate.people.error', errors[0]?.code ?? 'UNKNOWN_ERROR');
  span.error(new Error(errors[0]?.code ?? 'UNKNOWN_ERROR'));
}

/**
 * One read as a span (`teammate.people.list` / `.card`) under whatever the
 * caller runs it in (the pane's flow), so the harness request is its child.
 */
function tracedRead<W extends TeammatePeopleAnswer | TeammatePersonAnswer, T>(
  name: string,
  agentUserId: string,
  request: () => Promise<TeammatePeopleResult<W>>,
  toRead: (answer: W) => PeopleRead<T>
): Promise<PeopleReadResult<T>> {
  return Telemetry.span(name, async (span) => {
    const recorded = recordAgentTelemetryId(span, agentUserId);
    const result = await request();
    await recorded;
    if (result.isErr()) {
      // The harness doesn't serve the read here: its flag is off, or this
      // build is ahead of it. Owners only reach the read, so it is no refusal.
      if (result.error.some(({ code }) => code === 'NOT_FOUND')) {
        span.setAttr('teammate.people.state', 'not_found');
        return ok({ state: 'notYet' });
      }
      recordFailure(span, result.error);
      return err(result.error);
    }
    recordAnswer(span, result.value);
    return ok(toRead(result.value));
  });
}

/** A `PeopleSource` over a harness client; tests pass a fake one. */
export function createHarnessPeopleSource(
  client: TeammatePeopleClient,
  agentUserId: string
): PeopleSource {
  return {
    list: () =>
      tracedRead(
        'teammate.people.list',
        agentUserId,
        () => client.list(agentUserId),
        toPeopleRead
      ),
    card: (key) =>
      tracedRead(
        'teammate.people.card',
        agentUserId,
        () => client.card(agentUserId, key),
        toPersonRead
      ),
  };
}

/** The teammate's people through the harness, as the app reads them. */
export function harnessPeopleSourceFor(agentUserId: string): PeopleSource {
  return createHarnessPeopleSource(teammatePeopleClient, agentUserId);
}
