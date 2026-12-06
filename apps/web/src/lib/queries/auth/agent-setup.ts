import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { authServiceClient } from '@service-auth/client';
import type { AgentSetupParams } from '@service-auth/generated/schemas/agentSetupParams';
import { useMutation } from '@tanstack/solid-query';

/**
 * Finishes an agent's setup: mints its SDK token the first time, and replaces
 * it (revoking the old one) only with `rotate`. Never retried automatically: a
 * repeated rotate would revoke the token the first attempt returned.
 */
export function useAgentSetupMutation() {
  return useMutation(() => ({
    mutationFn: (params: AgentSetupParams) =>
      Telemetry.span('agent.setup', (span) => {
        span.setAttr('rotate', params.rotate === true);
        return throwOnErr(
          async () => await authServiceClient.agentSetup(params)
        );
      }),
  }));
}
