import { fireAndForget } from '@core/util/fireAndForget';
import {
  type AgentModelTarget,
  useAgentModelsQuery,
} from '@queries/agents/models';
import { providerCredentialRejectedMessage } from '@queries/agents/probe-errors';
import { ModelHarnessDto } from '@service-agent-harness/generated/schemas/modelHarnessDto';
import { type Accessor, createEffect, on } from 'solid-js';
import type { RosterAgent } from '../core/roster';

/**
 * Disabled-query placeholder. `useQuery` still wants a target for its key;
 * this one is never fetched and does not collide with a live catalog.
 */
const IDLE_MODEL_TARGET: AgentModelTarget = {
  harness: 'in-memory',
  harnessId: 'composer-idle',
};

/** Map a roster entry to the same discovery target used by agent settings. */
export function composerModelTarget(
  agent: Pick<RosterAgent, 'harness' | 'harnessId'> | undefined
): AgentModelTarget | undefined {
  if (!agent) return;
  const requested =
    agent.harness === 'macro-inmem' ? 'in-memory' : agent.harness;
  const harness = Object.values(ModelHarnessDto).find(
    (value) => value === requested
  );
  if (!harness) return;
  if (harness === 'macrod') {
    return agent.harnessId
      ? { harness, harnessId: agent.harnessId }
      : undefined;
  }
  return { harness };
}

/**
 * Whether to ask for this agent's catalog. A paired machine that is off or
 * unreachable still answers with the catalog it last reported (`cachedAt`),
 * so a selection that follows a release channel resolves against it; the
 * other runtimes have nothing to say until they are connected.
 */
function discoverable(agent: RosterAgent): boolean {
  return agent.runtime.connected || agent.harness === 'macrod';
}

/** Keep discovery scoped to the selected runtime. */
export function createComposerModels(agent: Accessor<RosterAgent | undefined>) {
  const target = (): AgentModelTarget | undefined => {
    const selected = agent();
    const next = composerModelTarget(selected);
    return next && selected && discoverable(selected) ? next : undefined;
  };
  // `useQueries` exposes `data` as a Solid resource, so reading it suspends
  // on every update — including after success. The composer lives under
  // <Suspense>; that suspend detaches the editor and closes an open mention
  // menu. `useQuery` only suspends while `data` is still undefined, and the
  // isSuccess gate below skips that read.
  const query = useAgentModelsQuery(
    () => target() ?? IDLE_MODEL_TARGET,
    () => target() !== undefined
  );
  const data = () => (target() && query.isSuccess ? query.data : undefined);
  const cachedAt = () => data()?.cachedAt ?? undefined;
  // A machine that comes back replaces the catalog it last reported, or the
  // error it gave while away. Only the change does: a connected machine whose
  // probe failed is served its last catalog too, and asking again on every
  // mount would undo the query's stale time.
  createEffect(
    on(
      () => agent()?.runtime.connected === true,
      (connected, wasConnected) => {
        // The first run has no previous value: mounting is not a change.
        if (!connected || wasConnected !== false || !target()) return;
        if (query.isError || cachedAt())
          fireAndForget(query.refetch(), 'agents.models.revalidate');
      }
    )
  );
  return {
    /** The live catalog, or the one an offline machine last reported. */
    models: () => data()?.models ?? [],
    currentModel: () => data()?.currentModel ?? undefined,
    /**
     * Only a complete supported catalog probed live can invalidate a saved
     * choice; one remembered from before the machine went away may be stale.
     */
    available: () => data()?.status === 'available' && !cachedAt(),
    /** When an offline machine last reported {@link models}; absent when live. */
    cachedAt,
    /** Discovery is in flight, so {@link models} is empty for now, not for good. */
    pending: () => target() !== undefined && query.isPending,
    message: () => {
      const selected = agent();
      if (!selected?.runtime.connected && (!target() || query.isError))
        return 'Connect the machine to load models.';
      if (!target()) return 'This machine does not provide model discovery.';
      if (query.isError)
        return (
          providerCredentialRejectedMessage(query.error) ??
          'Could not load models from this machine.'
        );
      if (query.isPending) return 'Loading models…';
      if (data()?.status === 'unsupported') {
        return 'This machine does not provide model discovery.';
      }
      return 'This machine returned no models.';
    },
  };
}
