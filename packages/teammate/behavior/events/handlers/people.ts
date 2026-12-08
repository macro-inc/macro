import { behavior } from '@macro-inc/muppet/core/behavior';
import { inWake, type Wakes } from '../../agent/wakes.ts';
import type { ChatContext } from '../../capabilities/chat/context.ts';
import {
  Conversation,
  conversationsSource,
} from '../../capabilities/chat/entry.ts';
import { present } from '../../capabilities/people/card.ts';
import { logStream } from '../../capabilities/people/config.ts';
import type { PeopleContext } from '../../capabilities/people/context.ts';
import type { Section } from './prompt.ts';

/** What a reply run's cards are logged as. */
const replyRun = 'reply';
/** The history a reply's cards look back over for who else is talking. */
const historyLines = 20;

/** The conversation a wake is replying to, or undefined when the wake is about something else. */
const conversationOf = (event: {
  readonly name: string;
  readonly payload: unknown;
}): Conversation | undefined => {
  if (event.name !== conversationsSource) return undefined;
  const parsed = Conversation.safeParse(event.payload);
  return parsed.success ? parsed.data : undefined;
};

type Wake = {
  readonly wake: { readonly event: Parameters<typeof conversationOf>[0] };
};

/** Before the agent wakes to answer a conversation: how it feels about whoever is in it. */
export const showPeople: Section<
  Pick<PeopleContext, 'keeping' | 'log'> & Pick<ChatContext, 'history'>
> = async ({ wake, add }, { keeping, history, log }) => {
  const conversation = conversationOf(wake.event);
  if (conversation === undefined) return;
  try {
    const section = await keeping.section(
      present(
        conversation.messages,
        await history.recent(conversation.channelId, historyLines)
      ),
      replyRun
    );
    if (section !== '') add(section);
  } catch (error) {
    // A broken record costs the card, never the reply.
    await log.event(logStream, { card: replyRun, error: String(error) });
  }
};

/** After the agent has replied, or its reply run failed: the people in it are seen and the exchange appraised, and nothing waits for it. */
export const appraiseAfter = async (
  { wake }: Wake,
  {
    people,
    wakes,
  }: Pick<PeopleContext, 'people'> & { readonly wakes: Pick<Wakes, 'of'> }
): Promise<void> => {
  const conversation = conversationOf(wake.event);
  // Returns at once: the next wake never waits on a model reading this one.
  if (conversation !== undefined)
    inWake(wakes.of(wake.event.payload), () => people.appraise(conversation));
};

/** A reply run that failed: the people who talked to the agent still did. */
export const appraiseFailed = async (
  failure: ({ readonly kind: 'wake' } & Wake) | { readonly kind: 'handler' },
  context: Pick<PeopleContext, 'people'> & { readonly wakes: Pick<Wakes, 'of'> }
): Promise<void> => {
  if (failure.kind === 'wake')
    await appraiseAfter({ wake: failure.wake }, context);
};

/**
 * People around a reply: before the agent wakes to answer a conversation, it
 * is shown how it feels about whoever is in it; after it has replied (or the
 * run failed), the exchange is appraised. Neither can cost a reply: a broken
 * record costs the card, and the appraisal is started and never waited on.
 */
export const peopleHandlers = () =>
  behavior<PeopleContext & ChatContext & { readonly wakes: Wakes }>()
    .on((sources) => sources.hooks.postReply, appraiseAfter)
    .on((sources) => sources.hooks.failed, appraiseFailed);
