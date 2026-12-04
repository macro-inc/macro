/**
 * Requests the agent posted as cards for people to answer
 * (`requestFromPeople`). The vault's hint that one was answered grants
 * nothing, so the agent asks the vault: when the hint arrives, and on the
 * same schedule as access requests while any is open (an expiry sends no
 * hint). Each one that ended wakes the agent on its own, never as a side note
 * of a wake about something else. An answer is an item's handle (team, id,
 * kind, version), never its value.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { fill } from '../../prompt/fill.ts';
import { logStream, owner, requestsFile } from './config.ts';
import type { SecretsPorts } from './ports.ts';
import answeredWakeText from './request-answered-wake.md' with { type: 'text' };
import endedNoticeText from './request-ended-notice.md' with { type: 'text' };
import type { Answer } from './vault.ts';
import { CredentialNeed, type CredentialRequestState } from './wire.ts';

const Asked = z.array(
  z.object({
    teamId: z.string(),
    requestId: z.string(),
    channelId: z.string(),
    need: CredentialNeed,
    host: z.string().nullable(),
    /** What the agent said it needed it for, in its own words. */
    purpose: z.string(),
    /** The conversation the card is in, as a link. */
    link: z.string(),
  })
);
export type Asked = z.infer<typeof Asked>[number];

/** How an open request ended. */
export type Ended =
  | {
      readonly asked: Asked;
      readonly outcome: 'answered';
      readonly item: NonNullable<CredentialRequestState['item']>;
    }
  | {
      readonly asked: Asked;
      readonly outcome: 'declined' | 'expired' | 'gone';
    };

type Files = Pick<Base, 'disk' | 'join' | 'state'>;

const file = ({ join, state }: Pick<Base, 'join' | 'state'>): string =>
  join(state.run(owner), requestsFile);

export const readAsked = async (context: Files): Promise<Asked[]> => {
  const text = await context.disk.read(file(context));
  if (text === undefined) return [];
  const parsed = (() => {
    try {
      return Asked.safeParse(JSON.parse(text));
    } catch {
      return undefined;
    }
  })();
  return parsed?.success === true ? parsed.data : [];
};

const writeAsked = (context: Files, asked: readonly Asked[]): Promise<void> =>
  context.disk.write(file(context), `${JSON.stringify(asked, null, 2)}\n`);

/**
 * Records an open request. Asking again for the same one keeps the first
 * record: the card people see still says what the first ask said.
 */
export const addAsked = async (
  context: Files,
  request: Asked
): Promise<void> => {
  const asked = await readAsked(context);
  if (asked.some(({ requestId }) => requestId === request.requestId)) return;
  await writeAsked(context, [...asked, request]);
};

/**
 * What the vault's answers mean for the open requests. One it couldn't be
 * asked about, still open, or waiting on the item's reviewers keeps waiting.
 */
export const settleAsked = (
  asked: readonly Asked[],
  answers: ReadonlyMap<string, Answer<CredentialRequestState>>
): { readonly waiting: Asked[]; readonly ended: Ended[] } => {
  const waiting: Asked[] = [];
  const ended: Ended[] = [];
  for (const request of asked) {
    const answer = answers.get(request.requestId);
    if (answer === undefined) {
      waiting.push(request);
      continue;
    }
    if (answer.kind === 'refused') {
      if (answer.code === 'not_found')
        ended.push({ asked: request, outcome: 'gone' });
      else waiting.push(request);
      continue;
    }
    const { status, item } = answer.value;
    if (status === 'answered' && item !== null)
      ended.push({ asked: request, outcome: 'answered', item });
    else if (status === 'declined' || status === 'expired')
      ended.push({ asked: request, outcome: status });
    else waiting.push(request);
  }
  return { waiting, ended };
};

const needNames: Record<CredentialNeed, string> = {
  login: 'a login',
  card: 'a payment card',
  code: 'a one-time code',
  api_key: 'an API key',
};

const what = ({ asked }: Ended): string =>
  `${needNames[asked.need]}${asked.host === null ? '' : ` for ${asked.host}`}`;

const line = (ended: Ended): string => {
  const asked = `${what(ended)} (you asked: "${ended.asked.purpose}", in ${ended.asked.link})`;
  if (ended.outcome === 'answered')
    return `- ${asked}: answered with the vault item \`${ended.item.itemId}\` (team \`${ended.item.teamId}\`, kind \`${ended.item.kind}\`, version ${ended.item.version}). It is usable now through your vault functions; pass it as \`item\` with that team, id and kind.`;
  if (ended.outcome === 'declined') return `- ${asked}: declined.`;
  if (ended.outcome === 'expired')
    return `- ${asked}: nobody answered in time, so the card expired.`;
  return `- ${asked}: the request is gone.`;
};

/** The wake that requests which ended give the agent. */
export const answeredWake = (ended: readonly Ended[]): string =>
  fill(answeredWakeText, { requests: ended.map(line).join('\n') });

const outcomeOf = ({ outcome }: Ended): string =>
  match(outcome)
    .with('answered', () => 'answered with a vault item')
    .with('declined', () => 'declined')
    .with('expired', () => 'nobody answered in time, so it expired')
    .with('gone', () => 'it is gone')
    .exhaustive();

/**
 * What the agent posts, with no model turn, in a conversation where requests
 * ended and its wake said nothing there: the outcome, so nobody waits on it.
 */
export const endedNotice = (ended: readonly Ended[]): string =>
  fill(endedNoticeText, {
    requests: ended
      .map(
        (one) => `- ${what(one)} ("${one.asked.purpose}"): ${outcomeOf(one)}.`
      )
      .join('\n'),
  });

/**
 * Asks the vault about every open request and keeps the ones still waiting.
 * Returns the ones that ended. Polling is the caller's: it runs while this
 * or an access request waits (`keepPolling`).
 */
export const checkCredentialRequests = (
  context: Files & Pick<Base, 'log'> & { readonly secrets: SecretsPorts }
): Promise<Ended[]> => {
  // A hint and the schedule may ask at once: one at a time per state file,
  // so a request that ended is reported once.
  const key = file(context);
  const turn = (checking.get(key) ?? Promise.resolve()).then(() =>
    check(context)
  );
  checking.set(
    key,
    turn.then(
      () => undefined,
      () => undefined
    )
  );
  return turn;
};

const checking = new Map<string, Promise<void>>();

const check = async (
  context: Files & Pick<Base, 'log'> & { readonly secrets: SecretsPorts }
): Promise<Ended[]> => {
  const { vault } = context.secrets;
  const asked = await readAsked(context);
  if (asked.length === 0) return [];
  const answers = new Map(
    await Promise.all(
      asked.map(
        async ({ teamId, requestId }) =>
          [requestId, await vault.credentialRequest(teamId, requestId)] as const
      )
    )
  );
  const { waiting, ended } = settleAsked(asked, answers);
  await writeAsked(context, waiting);
  for (const one of ended)
    await context.log.event(logStream, {
      op: 'credential_request',
      request: one.asked.requestId,
      wake: answers.get(one.asked.requestId)?.wake,
      outcome: one.outcome,
    });
  return ended;
};
