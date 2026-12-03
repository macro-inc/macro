/**
 * Requests the agent posted as cards for people to answer
 * (`requestFromPeople`). The vault's hint that one was answered grants
 * nothing, so the agent asks, as it does about access requests: on each wake,
 * and on the same schedule while any is open. An answer is an item's handle
 * (team, id, kind, version), never its value.
 */
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { fill } from '../../prompt/fill.ts';
import { logStream, owner, requestsFile } from './config.ts';
import type { SecretsPorts } from './ports.ts';
import answeredNoteText from './request-answered-note.md' with { type: 'text' };
import answeredWakeText from './request-answered-wake.md' with { type: 'text' };
import type { Answer } from './vault.ts';
import { CredentialNeed, type CredentialRequestState } from './wire.ts';

const Asked = z.array(
  z.object({
    teamId: z.string(),
    requestId: z.string(),
    channelId: z.string(),
    need: CredentialNeed,
    host: z.string().nullable(),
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

/** Records an open request, replacing an earlier record of the same one. */
export const addAsked = async (context: Files, request: Asked): Promise<void> =>
  writeAsked(context, [
    ...(await readAsked(context)).filter(
      ({ requestId }) => requestId !== request.requestId
    ),
    request,
  ]);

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

const line = (ended: Ended): string => {
  const what = `${needNames[ended.asked.need]}${ended.asked.host === null ? '' : ` for ${ended.asked.host}`}`;
  if (ended.outcome === 'answered')
    return `- ${what}: answered with the vault item \`${ended.item.itemId}\` (team \`${ended.item.teamId}\`, kind \`${ended.item.kind}\`, version ${ended.item.version}). It is usable now through your vault functions; pass it as \`item\` with that team, id and kind.`;
  if (ended.outcome === 'declined') return `- ${what}: declined.`;
  if (ended.outcome === 'expired')
    return `- ${what}: nobody answered in time, so the card expired.`;
  return `- ${what}: the request is gone.`;
};

const lines = (ended: readonly Ended[]): string => ended.map(line).join('\n');

/** The request an answer wakes the agent with. */
export const answeredWake = (ended: readonly Ended[]): string =>
  fill(answeredWakeText, { requests: lines(ended) });

/** What a wake is told of answers it came across. */
export const answeredNote = (ended: readonly Ended[]): string =>
  fill(answeredNoteText, { requests: lines(ended) });

/**
 * Asks the vault about every open request and keeps the ones still waiting.
 * Returns the ones that ended. Polling is the caller's: it runs while this
 * or an access request waits (`keepPolling`).
 */
export const checkCredentialRequests = async (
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
