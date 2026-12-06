import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { AgentConversationTarget } from '../core/recent-conversations';
import { followRoutedConversation } from './routed-conversation';

const SESSION: AgentConversationTarget = {
  type: 'agent_session',
  id: 'session-a',
};

function mountWorkspace(initial: AgentConversationTarget | undefined) {
  const [route, setRoute] = createSignal(initial);
  // The workspace starts on the conversation its route named at mount.
  const [selected, setSelected] = createSignal(initial?.id);
  followRoutedConversation({
    route,
    shows: (id) => selected() === id,
    select: (conversation) => setSelected(conversation.id),
    clear: () => setSelected(undefined),
  });
  return { setRoute, selected };
}

describe('followRoutedConversation', () => {
  it('opens the conversation Back lands on when the route arrives after mount', () => {
    // On Back the workspace mounts while its split still shows the page being
    // left, and the split catches up before the workspace's effects run.
    const workspace = createRoot((dispose) => {
      const mounted = mountWorkspace(undefined);
      mounted.setRoute(SESSION);
      return { ...mounted, dispose };
    });
    expect(workspace.selected()).toBe('session-a');
    workspace.dispose();
  });

  it('keeps the conversation it mounted on and follows later navigation', () => {
    const workspace = createRoot((dispose) => ({
      ...mountWorkspace(SESSION),
      dispose,
    }));
    expect(workspace.selected()).toBe('session-a');
    workspace.setRoute({ type: 'chat', id: 'chat-b' });
    expect(workspace.selected()).toBe('chat-b');
    workspace.setRoute(undefined);
    expect(workspace.selected()).toBeUndefined();
    workspace.dispose();
  });
});
