import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { SetCompanyLogoResponse } from '@service-cognition/generated/tools/schemas';

/** Live completion effects survive transcript rebases without replaying history. */
export function createCompanyLogoCompletions(
  completed: (call: {
    sessionId: string;
    messageId: string;
    partIndex: number;
    id: string;
    companyId: string;
  }) => void
) {
  const seen = new Set<string>();
  const active = new Set<string>();
  const observe = (
    message: Pick<FoldedMessage, 'agentSessionId' | 'key' | 'parts'>,
    historical = false
  ) => {
    message.parts.forEach((part, partIndex) => {
      if (part.kind !== 'tool_use') return;
      const name = part.name.kind === 'mcp' ? part.name.tool : part.name.name;
      if (
        name !== 'SetCompanyLogo' ||
        (part.name.kind === 'mcp' && part.name.server !== 'macro')
      )
        return;
      const key = `${message.agentSessionId}:${part.id}`;
      if (part.status === 'pending' || part.status === 'running') {
        active.add(key);
        return;
      }
      if (
        part.status !== 'completed' ||
        part.detail.kind !== 'macro' ||
        part.detail.error
      )
        return;
      if (seen.has(key)) return;
      const response = SetCompanyLogoResponse.safeParse(part.detail.output);
      if (!response.success) return;
      seen.add(key);
      if (!historical || active.has(key))
        completed({
          sessionId: message.agentSessionId,
          messageId: message.key,
          partIndex,
          id: part.id,
          companyId: response.data.companyId,
        });
      active.delete(key);
    });
  };
  const baselines = new Set<string>();
  return {
    /** Establish an empty historical boundary before a new session's first snapshot loads. */
    beginLive(sessionId: string) {
      baselines.add(sessionId);
    },
    message: observe,
    snapshot(
      sessionId: string,
      messages: Pick<FoldedMessage, 'agentSessionId' | 'key' | 'parts'>[]
    ) {
      const historical = !baselines.has(sessionId);
      baselines.add(sessionId);
      messages.forEach((message) => observe(message, historical));
    },
  };
}
