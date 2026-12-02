import { makePersistedState } from '@app/lib/persistence';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { createStore } from 'solid-js/store';
import { z } from 'zod';
import {
  type AgentLook,
  PORTRAIT_BACKGROUNDS,
  PORTRAIT_COLOURS,
} from '../core/agent-portrait';

const looksSchema = z.record(
  z.string().min(1),
  z.object({
    colour: z.enum(PORTRAIT_COLOURS),
    background: z.enum(PORTRAIT_BACKGROUNDS),
  })
);

const storage = createUserScopedStorage('agents-view-agent-looks-v1');

/**
 * The colour and background picked for an agent's generated portrait,
 * remembered per person in this browser. Agents have no field for it, so
 * another device or a teammate sees the dealt portrait instead.
 */
export function createAgentLooks(userId: string | undefined) {
  const [looks, setLooks] = makePersistedState(
    createStore<Record<string, AgentLook | undefined>>({}),
    {
      storages: {
        restore: () => {
          if (!userId) return;
          const raw = storage.read(userId);
          if (!raw) return;
          const parsed = looksSchema.safeParse(JSON.parse(raw));
          return parsed.success ? parsed.data : undefined;
        },
        write: (value) => {
          if (userId) storage.write(userId, JSON.stringify(value));
        },
      },
    }
  );

  return {
    // Read the key even while absent so Solid tracks a later pick.
    look: (agentId: string) => looks[agentId],
    keep: (agentId: string, look: AgentLook) => {
      if (agentId) setLooks(agentId, look);
    },
  };
}
