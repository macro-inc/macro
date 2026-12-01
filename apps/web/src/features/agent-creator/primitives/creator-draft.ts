import {
  makePersistedState,
  type PersistenceStorage,
} from '@app/lib/persistence';
import { createSignal } from 'solid-js';
import { z } from 'zod';
import { CREATOR_STEPS } from '../core/steps';

const STORAGE_KEY = 'macro:agent-creator-draft';

const draftSchema = z.object({
  teamId: z.string().min(1),
  name: z.string(),
  step: z.enum(CREATOR_STEPS),
});

/** An agent being created, put aside to update the card. */
export type AgentCreatorDraft = z.infer<typeof draftSchema>;

/**
 * Kept in this tab's sessionStorage, so it survives Billing and the card
 * page's full-page round trip. Storage failures only lose the draft.
 */
const DRAFT_STORAGE: PersistenceStorage<AgentCreatorDraft | undefined> = {
  restore: () => {
    try {
      const raw = sessionStorage.getItem(STORAGE_KEY);
      if (!raw) return undefined;
      const result = draftSchema.safeParse(JSON.parse(raw));
      return result.success ? result.data : undefined;
    } catch {
      return undefined;
    }
  },
  write: (draft) => {
    try {
      if (draft) sessionStorage.setItem(STORAGE_KEY, JSON.stringify(draft));
      else sessionStorage.removeItem(STORAGE_KEY);
    } catch {
      // Unavailable storage only loses the draft.
    }
  },
};

/**
 * The name and step an admin had reached when Update card sent them to
 * Billing, for the team they were adding to. The next creator for that team
 * starts from it; adding the agent or leaving forgets it.
 */
export function createAgentCreatorDraft(teamId: string) {
  const [draft, setDraft] = makePersistedState(
    createSignal<AgentCreatorDraft>(),
    { storages: DRAFT_STORAGE }
  );
  const saved = draft();
  return {
    /** What to start the creator from, read once as it opens. */
    initial: saved?.teamId === teamId ? saved : undefined,
    save: (fields: Omit<AgentCreatorDraft, 'teamId'>) =>
      setDraft({ teamId, ...fields }),
    forget: () => setDraft(undefined),
  };
}
