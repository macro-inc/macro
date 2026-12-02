import { createStore, produce } from 'solid-js/store';
import { randomLook } from '../core/agent-portrait';
import type { AgentFace } from '../core/character';

/**
 * Agents being invited. Invite Agent opens a conversation under a temporary
 * channel id, as a DM with someone you haven't messaged yet does: the
 * creator fills it, the Chat list shows it with the name as it is typed,
 * and Add replaces it with the agent's real DM. Nothing exists on the
 * server until then.
 *
 * Drafts live only in this tab's memory. An id this tab doesn't know (a
 * reload, a restored layout) opens nothing.
 */
const AGENT_DRAFT_PREFIX = 'agent-draft-';

/** What the creator has so far, kept across leaving and reopening it. */
export type AgentDraft = {
  id: string;
  name: string;
  face: AgentFace;
  role: string;
  personality: string;
};

const [drafts, setDrafts] = createStore<Record<string, AgentDraft>>({});

export function isAgentDraftId(id: string | undefined): boolean {
  return !!id?.startsWith(AGENT_DRAFT_PREFIX);
}

/** The draft being invited, or a new one: one at a time per tab. */
export function openAgentDraftId(): string {
  const open = Object.keys(drafts)[0];
  if (open) return open;
  const id = `${AGENT_DRAFT_PREFIX}${crypto.randomUUID()}`;
  setDrafts(id, {
    id,
    name: '',
    face: { kind: 'portrait', look: randomLook() },
    role: '',
    personality: '',
  });
  return id;
}

/** The draft a temporary id stands for, if this tab opened it. */
export function agentDraft(id: string | undefined): AgentDraft | undefined {
  return id ? drafts[id] : undefined;
}

/** Every open draft, for the Chat list. */
export function agentDrafts(): AgentDraft[] {
  return Object.values(drafts);
}

/** Keeps what the creator has, so the list and a reopened creator show it. */
export function updateAgentDraft(
  id: string,
  fields: Partial<Omit<AgentDraft, 'id'>>
): void {
  if (!drafts[id]) return;
  setDrafts(id, fields);
}

/** Drops a draft once its agent was added (or the invite was abandoned). */
export function settleAgentDraft(id: string): void {
  setDrafts(
    produce((all) => {
      delete all[id];
    })
  );
}
