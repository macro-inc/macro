import { describe, expect, it } from 'vitest';
import {
  agentDraft,
  agentDrafts,
  dismissAgentDraft,
  forgetAgentDraft,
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

    settleAgentDraft(id, 'channel-ada');
    expect(agentDraft(id)).toBeUndefined();
    // The list keeps it, as the agent's DM, until it lists that DM.
    expect(agentDrafts().map((draft) => draft.channelId)).toEqual([
      'channel-ada',
    ]);
    const next = openAgentDraftId();
    expect(next).not.toBe(id);

    forgetAgentDraft(id);
    forgetAgentDraft(next);
    expect(agentDrafts()).toEqual([]);
  });

  it('dismissing ends a draft not added yet, never an added one', () => {
    const left = openAgentDraftId();
    updateAgentDraft(left, { name: 'Ada' });
    dismissAgentDraft(left);
    expect(agentDraft(left)).toBeUndefined();
    expect(agentDrafts()).toEqual([]);

    const added = openAgentDraftId();
    settleAgentDraft(added, 'channel-bo');
    dismissAgentDraft(added);
    expect(agentDrafts().map((draft) => draft.channelId)).toEqual([
      'channel-bo',
    ]);
    forgetAgentDraft(added);
  });

  it('knows nothing of ids this tab did not open', () => {
    expect(agentDraft('agent-draft-elsewhere')).toBeUndefined();
    expect(isAgentDraftId('pending-dm-1')).toBe(false);
  });
});
