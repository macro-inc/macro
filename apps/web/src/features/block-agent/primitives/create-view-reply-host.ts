import type { ViewReplyHost } from '@app/features/dynamic-ui/context/generative-ui';
import { stripAgentContext } from '@macro-inc/lexical-core/utils/parsers';
import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { ResultAsync } from 'neverthrow';
import type { AgentSessionState } from '../context/AgentSessionContext';

/** The text of the first message the person sent after a turn. */
export function answerAfter(
  messages: readonly FoldedMessage[],
  turn: number
): string | undefined {
  const reply = messages.find(
    (message) => message.author.kind === 'user' && message.turn > turn
  );
  if (!reply) return undefined;
  return reply.parts
    .flatMap((part) =>
      part.kind === 'text' ? [stripAgentContext(part.text)] : []
    )
    .join('\n')
    .trim();
}

/**
 * How a view the agent showed in a turn answers it: a pick is sent as the
 * person's next prompt in this session, as the composer sends one, and the
 * first message after the turn is the answer.
 */
export function createViewReplyHost(
  session: AgentSessionState,
  turn: () => number
): ViewReplyHost {
  const canReply = () =>
    !!session.sessionId() && session.session()?.canEdit !== false;
  return {
    canReply,
    answer: () => answerAfter(session.messages(), turn()),
    send: async (text) => {
      if (!canReply()) return false;
      const issued = session.issue({ type: 'prompt', prompt: text });
      if (!issued) return false;
      const result = await ResultAsync.fromPromise(issued, () => undefined);
      return result.isOk() && result.value.isOk();
    },
  };
}
