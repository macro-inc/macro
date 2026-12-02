import { describe, expect, it } from 'vitest';
import {
  agentDraft,
  agentDrafts,
  isAgentDraftId,
  openAgentDraftId,
  settleAgentDraft,
  updateAgentDraft,
} from './agent-drafts';

describe('agent drafts', () => {
  it('reuses the open draft until it is settled', () => {
    const id = openAgentDraftId();
    expect(isAgentDraftId(id)).toBe(true);
    expect(openAgentDraftId()).toBe(id);

    updateAgentDraft(id, { name: 'Ada', role: 'Support' });
    expect(agentDraft(id)).toEqual({
      id,
      name: 'Ada',
      face: { kind: 'portrait', look: expect.any(Object) },
      role: 'Support',
      personality: '',
    });
    expect(agentDrafts().map((draft) => draft.id)).toEqual([id]);

    settleAgentDraft(id);
    expect(agentDraft(id)).toBeUndefined();
    expect(openAgentDraftId()).not.toBe(id);
  });

  it('knows nothing of ids this tab did not open', () => {
    expect(agentDraft('agent-draft-elsewhere')).toBeUndefined();
    expect(isAgentDraftId('pending-dm-1')).toBe(false);
  });
});
