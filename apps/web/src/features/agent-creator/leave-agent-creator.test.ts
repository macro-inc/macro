import { agentDmRouteId } from '@app/features/agents-view/core/route';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { describe, expect, it, vi } from 'vitest';
import { canDismissAgentCreator } from './core/add-state';
import {
  dismissSidebarAgentDraft,
  leaveAgentCreator,
  shouldCaptureAgentsRoute,
} from './leave-agent-creator';
import {
  agentDraft,
  dismissAgentDraft,
  openAgentDraftId,
} from './primitives/agent-drafts';
import { isInsideBackdropClientArea } from './views/shared/dismiss-guards';

function fakeHandle(canGoBack: boolean) {
  return {
    canGoBack: () => canGoBack,
    goBack: vi.fn(),
    replace: vi.fn(),
    close: vi.fn(),
  };
}

describe('canDismissAgentCreator', () => {
  it('blocks dismissal only while an add request is in flight', () => {
    expect(canDismissAgentCreator({ kind: 'editing' })).toBe(true);
    expect(canDismissAgentCreator({ kind: 'adding' })).toBe(false);
    expect(canDismissAgentCreator({ kind: 'no_room' })).toBe(true);
    expect(canDismissAgentCreator({ kind: 'no_computer' })).toBe(true);
    expect(
      canDismissAgentCreator({ kind: 'refused', reason: 'unavailable' })
    ).toBe(true);
    expect(
      canDismissAgentCreator({
        kind: 'added',
        agent: {
          userId: 'macro|ada@agents.macro.invalid',
          teamId: 'team-1',
          name: 'Ada',
          jobDescription: '',
          personality: '',
          computerId: 'comp-1',
          status: 'provisioning',
          createdAt: '2026-12-08T00:00:00Z',
        },
      })
    ).toBe(true);
  });
});

describe('shouldCaptureAgentsRoute', () => {
  it('excludes ephemeral agent draft routes from view restoration', () => {
    expect(
      shouldCaptureAgentsRoute({
        type: 'component',
        id: agentDmRouteId('agent-draft-123'),
      })
    ).toBe(false);
    expect(
      shouldCaptureAgentsRoute({
        type: 'component',
        id: 'agents',
        params: { agentsRoute: agentDmRouteId('agent-draft-456') },
      })
    ).toBe(false);
    expect(
      shouldCaptureAgentsRoute({
        type: 'component',
        id: agentDmRouteId('channel-real-dm'),
      })
    ).toBe(true);
    expect(shouldCaptureAgentsRoute({ type: 'component', id: 'agents' })).toBe(
      true
    );
  });
});

describe('leaveAgentCreator', () => {
  it('dismisses the draft and leaves the Agents workspace DM route', () => {
    const draftId = 'agent-draft-1';
    const handle = fakeHandle(true);
    const dismissDraft = vi.fn();
    const leaveAgents = vi.fn();
    const content: SplitContent = {
      type: 'component',
      id: agentDmRouteId(draftId),
    };

    leaveAgentCreator({ draftId, content, handle, dismissDraft, leaveAgents });

    expect(dismissDraft).toHaveBeenCalledWith(draftId);
    expect(leaveAgents).toHaveBeenCalledWith(handle);
    expect(handle.close).not.toHaveBeenCalled();
  });

  it('matches component params.agentsRoute before content.id', () => {
    const draftId = 'agent-draft-param';
    const handle = fakeHandle(true);
    const dismissDraft = vi.fn();
    const leaveAgents = vi.fn();
    const content: SplitContent = {
      type: 'component',
      id: 'agents',
      params: { agentsRoute: agentDmRouteId(draftId) },
    };

    leaveAgentCreator({ draftId, content, handle, dismissDraft, leaveAgents });

    expect(dismissDraft).toHaveBeenCalledWith(draftId);
    expect(leaveAgents).toHaveBeenCalledWith(handle);
    expect(handle.close).not.toHaveBeenCalled();
  });

  it('goes back when leaving a standalone channel split with history', () => {
    const draftId = 'agent-draft-2';
    const handle = fakeHandle(true);
    const dismissDraft = vi.fn();
    const leaveAgents = vi.fn();

    leaveAgentCreator({
      draftId,
      content: { type: 'channel', id: draftId },
      handle,
      dismissDraft,
      leaveAgents,
    });

    expect(dismissDraft).toHaveBeenCalledWith(draftId);
    expect(handle.goBack).toHaveBeenCalledTimes(1);
    expect(handle.close).not.toHaveBeenCalled();
    expect(leaveAgents).not.toHaveBeenCalled();
  });

  it('closes a standalone channel split when nothing is behind it', () => {
    const draftId = 'agent-draft-3';
    const handle = fakeHandle(false);
    const dismissDraft = vi.fn();
    const leaveAgents = vi.fn();

    leaveAgentCreator({
      draftId,
      content: { type: 'channel', id: draftId },
      handle,
      dismissDraft,
      leaveAgents,
    });

    expect(dismissDraft).toHaveBeenCalledWith(draftId);
    expect(handle.close).toHaveBeenCalledTimes(1);
    expect(handle.goBack).not.toHaveBeenCalled();
    expect(leaveAgents).not.toHaveBeenCalled();
  });

  it('only dismisses the draft when hosted inside another view such as Chat', () => {
    const draftId = 'agent-draft-4';
    const handle = fakeHandle(true);
    const dismissDraft = vi.fn();
    const leaveAgents = vi.fn();

    leaveAgentCreator({
      draftId,
      content: { type: 'component', id: 'channels' },
      handle,
      dismissDraft,
      leaveAgents,
    });

    expect(dismissDraft).toHaveBeenCalledWith(draftId);
    expect(handle.goBack).not.toHaveBeenCalled();
    expect(handle.close).not.toHaveBeenCalled();
    expect(leaveAgents).not.toHaveBeenCalled();
  });
});

describe('dismissSidebarAgentDraft', () => {
  it('leaves the Agents route even when displayedChannelId reactively clears on dismiss', () => {
    const draftId = openAgentDraftId();
    const leaveAgents = vi.fn();
    // Mirrors AgentsView's knownDm(props.dmChannelId), which returns undefined
    // as soon as dismissAgentDraft removes the draft from memory.
    const displayedChannelId = () =>
      agentDraft(draftId) ? draftId : undefined;

    dismissSidebarAgentDraft({
      draftId,
      displayedChannelId,
      dismissDraft: dismissAgentDraft,
      leaveAgents,
    });

    expect(agentDraft(draftId)).toBeUndefined();
    expect(displayedChannelId()).toBeUndefined();
    expect(leaveAgents).toHaveBeenCalledTimes(1);
  });

  it('leaves the current route unchanged when dismissing a different draft', () => {
    const draftId = openAgentDraftId();
    const leaveAgents = vi.fn();

    dismissSidebarAgentDraft({
      draftId,
      displayedChannelId: () => 'channel-other-dm',
      dismissDraft: dismissAgentDraft,
      leaveAgents,
    });

    expect(agentDraft(draftId)).toBeUndefined();
    expect(leaveAgents).not.toHaveBeenCalled();
  });
});

describe('isInsideBackdropClientArea', () => {
  const backdrop = {
    clientLeft: 1,
    clientTop: 1,
    clientWidth: 800,
    clientHeight: 600,
    getBoundingClientRect: () => ({ left: 100, top: 50 }),
  };

  it('returns true inside the client box and false on scrollbars or borders', () => {
    expect(
      isInsideBackdropClientArea({ clientX: 120, clientY: 70 }, backdrop)
    ).toBe(true);
    // Vertical scrollbar on the right edge (x = 905 - 100 - 1 = 804 >= 800).
    expect(
      isInsideBackdropClientArea({ clientX: 905, clientY: 200 }, backdrop)
    ).toBe(false);
    // Horizontal scrollbar on the bottom edge (y = 655 - 50 - 1 = 604 >= 600).
    expect(
      isInsideBackdropClientArea({ clientX: 200, clientY: 655 }, backdrop)
    ).toBe(false);
    // Left border / RTL left scrollbar (x < 0) and top border (y < 0).
    expect(
      isInsideBackdropClientArea({ clientX: 100, clientY: 200 }, backdrop)
    ).toBe(false);
    expect(
      isInsideBackdropClientArea({ clientX: 200, clientY: 50 }, backdrop)
    ).toBe(false);
  });

  it('allows clicks when the element has unmeasured zero dimensions', () => {
    expect(
      isInsideBackdropClientArea(
        { clientX: 0, clientY: 0 },
        {
          clientLeft: 0,
          clientTop: 0,
          clientWidth: 0,
          clientHeight: 0,
          getBoundingClientRect: () => ({ left: 0, top: 0 }),
        }
      )
    ).toBe(true);
  });
});
