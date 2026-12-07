import type {
  SplitHandle,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { routineContent } from '../../routines/routine-navigation';
import { agentsArchiveContent } from '../archive-navigation';
import type { AgentsPage } from '../core/pages';

/**
 * Open a workspace page, also when an Agents split is already mounted. The
 * new-conversation page takes `composerAgentId` to start in Code with that
 * coding agent selected.
 */
export function openAgentsPage(
  layout: Pick<SplitManager, 'openWithSplit'>,
  page: AgentsPage,
  params: Record<string, unknown> = {}
) {
  if (page === 'archived') {
    layout.openWithSplit(agentsArchiveContent(), {
      activate: true,
      search: {},
    });
    return;
  }
  if (page === 'routines') {
    layout.openWithSplit(
      routineContent(
        typeof params.routineId === 'string' ? params.routineId : undefined
      ),
      { activate: true, search: {} }
    );
    return;
  }
  const content = {
    type: 'component' as const,
    id: 'agents',
    preserveParams: true,
    params: {
      ...params,
      agentPage: page,
      agentPageRequest: crypto.randomUUID(),
    },
  };
  // The phone stack owns Back. Open a new entry instead of merging an
  // already-mounted Agents page into the current history entry.
  if (isTouchDevice()) {
    layout.openWithSplit(content, { activate: true, search: {} });
    return;
  }
  const split = layout.openWithSplit(content, { activate: true }).split;
  if (!split) return;
  const current = split.content();
  if (
    current.type !== 'component' ||
    current.params?.agentPageRequest !== content.params.agentPageRequest
  ) {
    split.replace({ next: content, mergeHistory: true });
  }
}

/**
 * Back from a workspace page: a step back through the pane's history, or the
 * conversation list when nothing is behind the page, as when a dock tap
 * resumed it or a link opened it.
 */
export function leaveAgentsPage(
  handle: Pick<SplitHandle, 'canGoBack' | 'goBack' | 'replace'>
) {
  if (handle.canGoBack()) {
    handle.goBack();
    return;
  }

  // The list shares the page's location, and the router ignores a navigation
  // to the location already shown unless it hands over new params: a fresh
  // request makes it a new visit.
  handle.replace({
    next: {
      type: 'component',
      id: 'agents',
      params: { agentPageRequest: crypto.randomUUID() },
    },
    mergeHistory: true,
  });
}
