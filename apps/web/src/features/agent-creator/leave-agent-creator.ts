import { parseAgentDmRoute } from '@app/features/agents-view/core/route';
import type {
  SplitContent,
  SplitHandle,
} from '@components/app/split-layout/layoutManager';
import { isAgentDraftId } from './primitives/agent-drafts';

/** The component route a split shows, as the Agents workspace names it. */
export function componentAgentsRoute(
  content: SplitContent
): string | undefined {
  if (content.type !== 'component') return undefined;
  const route = content.params?.agentsRoute;
  return typeof route === 'string' ? route : content.id;
}

/**
 * Whether view restoration should remember an Agents route. Ephemeral
 * `agent-draft-` URLs live only in memory and are dismissed when left;
 * capturing them would reopen a fresh creator on the next Agents rail click.
 */
export function shouldCaptureAgentsRoute(content: SplitContent): boolean {
  const route = componentAgentsRoute(content);
  if (!route) return true;
  const channelId = parseAgentDmRoute(route)?.channelId;
  return !isAgentDraftId(channelId);
}

/**
 * Dismisses an agent creator draft and leaves its route cleanly across every
 * host (Agents workspace split, standalone mobile/channel split, or Chat).
 */
export function leaveAgentCreator(options: {
  draftId: string;
  content: SplitContent;
  handle: Pick<SplitHandle, 'canGoBack' | 'goBack' | 'replace' | 'close'>;
  dismissDraft: (draftId: string) => void;
  leaveAgents: (
    handle: Pick<SplitHandle, 'canGoBack' | 'goBack' | 'replace'>
  ) => void;
}): void {
  const { draftId, content, handle, dismissDraft, leaveAgents } = options;
  dismissDraft(draftId);

  const route = componentAgentsRoute(content);
  if (route && parseAgentDmRoute(route)?.channelId === draftId) {
    leaveAgents(handle);
    return;
  }

  if (content.type === 'channel' && content.id === draftId) {
    if (handle.canGoBack()) {
      handle.goBack();
    } else {
      handle.close();
    }
  }
}

/**
 * Dismisses a sidebar draft row and leaves the Agents route when that draft
 * was the one currently displayed. Captures the displayed channel before
 * dismissing because `knownDm` is reactive and returns `undefined` as soon as
 * the draft is removed from memory.
 */
export function dismissSidebarAgentDraft(options: {
  draftId: string;
  displayedChannelId: () => string | undefined;
  dismissDraft: (draftId: string) => void;
  leaveAgents: () => void;
}): void {
  const wasDisplayed = options.displayedChannelId() === options.draftId;
  options.dismissDraft(options.draftId);
  if (wasDisplayed) options.leaveAgents();
}
