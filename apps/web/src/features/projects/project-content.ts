import { paneRoute } from '@app/routes/app-route';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import type { ProjectSection } from './core/project';

/**
 * The Tasks-hosted project route as split content. Its identity is the project
 * itself, so an open project split is found and retargeted; the legacy
 * `initiative-view` component would mount a redirect shim beside it instead.
 */
export function projectHostedContent(
  id: string,
  section: ProjectSection,
  discussionId?: string
): SplitContent {
  return {
    type: 'initiative',
    id,
    entryMetadata: {
      route: paneRoute(
        { id: 'view-tasks', params: {} },
        { id: 'tasks-project', params: { projectId: id, section } }
      ),
      search: {
        tasks: { tab: ['projects'] },
        ...(discussionId ? { project: { discussionId: [discussionId] } } : {}),
      },
    },
  };
}

/**
 * The claim a project's Tasks route holds. A view that shows a project inline
 * holds it too, so opening the project elsewhere finds that view.
 */
export function projectClaim(id: string): string {
  return `block:initiative:${id}`;
}
