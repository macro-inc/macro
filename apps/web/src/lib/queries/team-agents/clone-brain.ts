import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { agentGitClient } from '@service-agent-harness/agent-git';
import { recordAgentTelemetryId } from './telemetry-id';

export type { CloneToken } from '@service-agent-harness/agent-git';

/**
 * A single-use, read-only clone URL for the agent's repo, minted for the
 * team admin asking. Never cached: each one is spent by a clone. The span
 * never carries the URL, which is a credential.
 */
export async function mintCloneToken(agentUserId: string) {
  return await Telemetry.span('team-agent.clone-brain', async (span) => {
    // Hashed alongside the request; never rejects.
    const recorded = recordAgentTelemetryId(span, agentUserId);
    try {
      const token = await throwOnErr(() =>
        agentGitClient.createCloneToken(agentUserId)
      );
      span.setAttr('clone_token.expires_at', token.expiresAt);
      return token;
    } finally {
      await recorded;
    }
  });
}
