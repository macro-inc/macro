import { untilAborted } from '@core/util/abort-signal';
import { Telemetry } from '@macro-inc/observability';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import type { AgentMode } from '@service-agent-harness/generated/schemas';
import { ResultAsync } from 'neverthrow';

/**
 * How long a send waits for the answer: what the service allows its
 * classifier, so a request that is never answered holds the send no longer
 * than a slow one.
 */
const CHOICE_DEADLINE_MS = 3000;

/**
 * Whether the composer's Auto sends `prompt` to a chat or a coding agent.
 * Any failure (classifier unconfigured, slow, or out of quota, a request that
 * throws, or no answer by the deadline) means Chat, so a send never stalls on
 * the choice.
 */
export function chooseAgentMode(prompt: string): Promise<AgentMode> {
  return Telemetry.span('agent.mode_choice', async (span) => {
    const deadline = AbortSignal.timeout(CHOICE_DEADLINE_MS);
    // Raced as well as passed: a native request may not settle when aborted.
    const settled = await ResultAsync.fromPromise(
      untilAborted(
        agentHarnessServiceClient.chooseMode(prompt, deadline),
        deadline
      ),
      (cause) => cause
    );
    // A request that threw has no answer to read a reason from: keep its cause.
    if (settled.isErr() && !deadline.aborted) span.error(settled.error);
    const result = settled.andThen((answer) => answer);
    const mode = result.isOk() ? result.value.mode : 'chat';
    span.setAttr('agent.mode_choice.outcome', mode);
    span.setAttr('agent.mode_choice.fallback', result.isErr());
    span.setAttr(
      'agent.mode_choice.timed_out',
      result.isErr() && deadline.aborted
    );
    return mode;
  });
}
