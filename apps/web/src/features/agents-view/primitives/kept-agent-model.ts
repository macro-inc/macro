import { makePersistedState } from '@app/lib/persistence';
import { upgradeLegacySelection } from '@core/component/AI/constant/model-channels';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { createStore } from 'solid-js/store';

/**
 * Browser-local choices, isolated by account and agent; never changes an
 * agent's default. Each is a release channel (`channel:<id>`) or a pinned
 * model id.
 */
export function createKeptAgentModels(userId: string | undefined) {
  const storage = createUserScopedStorage('agents-view-kept-model-v2');
  const legacy = createUserScopedStorage('agents-view-kept-model-v1');
  const [models, setModels] = makePersistedState(
    createStore<Record<string, string | undefined>>({}),
    {
      storages: {
        restore: () => {
          if (!userId) return;
          const stored = storage.read(userId);
          const value: unknown = JSON.parse(
            stored ?? legacy.read(userId) ?? '{}'
          );
          if (!value || typeof value !== 'object' || Array.isArray(value))
            return;
          return Object.fromEntries(
            Object.entries(value)
              .filter(
                (entry): entry is [string, string] =>
                  entry[0].length > 0 &&
                  typeof entry[1] === 'string' &&
                  entry[1].length > 0
              )
              // Saved before channels: nobody could pin then, so a release
              // of a channel follows the channel. One the agent's list can't
              // resolve refuses to send rather than run another model.
              .map(([agentId, model]) => [
                agentId,
                stored === null ? upgradeLegacySelection(model) : model,
              ])
          );
        },
        write: (value) => {
          if (userId) storage.write(userId, JSON.stringify(value));
        },
      },
    }
  );

  return {
    model: (agentId: string) => {
      // Read the key even while absent so Solid tracks a later keep or forget.
      const model = models[agentId];
      return Object.hasOwn(models, agentId) ? model : undefined;
    },
    keep: (agentId: string, model: string) => {
      if (agentId && model) setModels(agentId, model);
    },
    forget: (agentId: string) => setModels(agentId, undefined),
  };
}
