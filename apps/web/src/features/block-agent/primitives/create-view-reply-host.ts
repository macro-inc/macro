import type {
  ReplyOutcome,
  ViewReplyHost,
} from '@app/features/dynamic-ui/context/generative-ui';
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

/** No turn is open, so a pick reaches an agent that is waiting for it. */
function turnIsOver(turn: string): boolean {
  return turn === 'idle' || turn === 'failed';
}

/**
 * How a view the agent showed in a turn answers it: a pick is sent as the
 * person's next prompt in this session, as the composer sends one and
 * tagged as a view's choice in prompt telemetry, and the first message after
 * the turn is the answer. Picks wait while the agent is mid-turn.
 */
export function createViewReplyHost(
  session: AgentSessionState,
  turn: () => number
): ViewReplyHost {
  const canReply = () =>
    !!session.sessionId() &&
    session.session()?.canEdit !== false &&
    turnIsOver(session.turn());
  return {
    canReply,
    answer: () => answerAfter(session.messages(), turn()),
    send: async (text): Promise<ReplyOutcome> => {
      if (!canReply()) return 'refused';
      const issued = session.issue(
        { type: 'prompt', prompt: text },
        { submitSurface: 'view_choice' }
      );
      if (!issued) return 'refused';
      const result = await ResultAsync.fromPromise(issued, () => undefined);
      // A request that never answered may have been taken: not sent twice.
      if (result.isErr()) return 'unknown';
      return result.value.isOk() ? 'sent' : 'refused';
    },
  };
}
