import { Telemetry } from '@macro-inc/observability';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import type { AgentMode } from '@service-agent-harness/generated/schemas';

/**
 * How long a send waits for the answer: what the service allows its
 * classifier, so a request that is never answered holds the send no longer
 * than a slow one.
 */
const CHOICE_DEADLINE_MS = 3000;

/**
 * Whether the composer's Auto sends `prompt` to a chat or a coding agent.
 * Any failure (classifier unconfigured, slow, or out of quota, or no answer by
 * the deadline) means Chat, so a send never stalls on the choice.
 */
export function chooseAgentMode(prompt: string): Promise<AgentMode> {
  return Telemetry.span('agent.mode_choice', async (span) => {
    const result = await agentHarnessServiceClient.chooseMode(
      prompt,
      AbortSignal.timeout(CHOICE_DEADLINE_MS)
    );
    const mode = result.isOk() ? result.value.mode : 'chat';
    span.setAttr('agent.mode_choice.outcome', mode);
    span.setAttr('agent.mode_choice.fallback', result.isErr());
    return mode;
  });
}
