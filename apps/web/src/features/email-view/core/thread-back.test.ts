import { paneRoute } from '@app/routes/app-route';
import { emailSplitRoute, emailThreadRoute } from '@app/routes/routes';
import { describe, expect, it } from 'vitest';
import {
  resumedMailEntryState,
  threadBackStepsThroughHistory,
} from './thread-back';

describe('threadBackStepsThroughHistory', () => {
  it.each(['search', 'home', 'documents', 'tasks', 'channels'])(
    'steps back to %s',
    (id) => {
      expect(threadBackStepsThroughHistory({ type: 'component', id })).toBe(
        true
      );
    }
  );

  it('opens the Mail list after a thread reached from Mail', () => {
    expect(
      threadBackStepsThroughHistory({ type: 'component', id: 'mail' })
    ).toBe(false);
  });

  it('opens the Mail list when nothing came before the thread', () => {
    expect(threadBackStepsThroughHistory(null)).toBe(false);
  });
});

describe('resumedMailEntryState', () => {
  it("brings a thread back as one Mail's list opened, keeping its other state", () => {
    const location = {
      route: paneRoute(
        { id: emailSplitRoute.id, params: {} },
        { id: emailThreadRoute.id, params: { threadId: 'thread-1' } }
      ),
    };
    expect(resumedMailEntryState({ 'soup.scroll': 120 }, location)).toEqual({
      'soup.scroll': 120,
      'email.listOpenedThread': 'thread-1',
    });
  });

  it('brings the list back as it was left', () => {
    const state = { 'soup.scroll': 120 };
    const location = {
      route: paneRoute({ id: emailSplitRoute.id, params: {} }),
    };
    expect(resumedMailEntryState(state, location)).toBe(state);
  });
});
