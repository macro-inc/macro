import { createStore, produce } from 'solid-js/store';
import { randomLook } from '../core/agent-portrait';
import type { AgentFace } from '../core/character';

/**
 * Agents being invited. Invite Agent opens a conversation under a temporary
 * channel id, as a DM with someone you haven't messaged yet does: the
 * creator fills it, the Agents list shows it with the name as it is typed,
 * and Add replaces it with the agent's real DM. Nothing exists on the
 * server until then.
 *
 * A draft is UI state only: in this tab's memory, never stored. It lasts
 * while its creator is open; leaving the creator without Add, or its row's
 * dismiss, ends it. An id this tab doesn't know (a reload, a restored
 * layout) opens a fresh draft in its place (`AgentsRouteView`).
 */
const AGENT_DRAFT_PREFIX = 'agent-draft-';

/** What the creator has so far, kept across leaving and reopening it. */
export type AgentDraft = {
  id: string;
  name: string;
  face: AgentFace;
  role: string;
  personality: string;
  /**
   * The agent's real DM, once added. The list keeps the row, now opening
   * that DM, until the DM itself is listed.
   */
  channelId?: string;
};

const [drafts, setDrafts] = createStore<Record<string, AgentDraft>>({});

export function isAgentDraftId(id: string | undefined): boolean {
  return !!id?.startsWith(AGENT_DRAFT_PREFIX);
}

/** The draft being invited, or a new one: one at a time per tab. */
export function openAgentDraftId(): string {
  const open = Object.values(drafts).find((draft) => !draft.channelId);
  if (open) return open.id;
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

/** The draft a temporary id stands for, if this tab opened it and it is
 * still being invited. */
export function agentDraft(id: string | undefined): AgentDraft | undefined {
  const draft = id ? drafts[id] : undefined;
  return draft?.channelId ? undefined : draft;
}

/** Every open draft, for the Agents list. */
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

/** Marks a draft added, with the agent's real DM in its place. */
export function settleAgentDraft(id: string, channelId: string): void {
  if (!drafts[id]) return;
  setDrafts(id, 'channelId', channelId);
}

/** Ends a draft not added yet: its creator was left, or its row dismissed. */
export function dismissAgentDraft(id: string): void {
  if (agentDraft(id)) forgetAgentDraft(id);
}

/** Forgets an added draft once the list shows its DM. */
export function forgetAgentDraft(id: string): void {
  setDrafts(
    produce((all) => {
      delete all[id];
    })
  );
}
