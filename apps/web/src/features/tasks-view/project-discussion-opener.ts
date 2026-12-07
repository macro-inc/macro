import type { ProjectSection } from '@app/features/projects/core/project';

type ShownProject = {
  section: ProjectSection;
  discussionId: string | undefined;
};

/**
 * A project pane's `goToLocationFromParams`: a discussion message sent by a
 * view that found the project already open here. Overview opens at it; one
 * the pane already shows there is asked for again, so it lands once more.
 */
export function projectDiscussionOpener(options: {
  shown: () => ShownProject;
  open: (discussionId: string) => unknown;
  landAgain: () => void;
}) {
  return async (location: Record<string, unknown>) => {
    const discussionId = location.discussionId;
    if (typeof discussionId !== 'string' || !discussionId) return;
    const shown = options.shown();
    if (shown.section === 'overview' && shown.discussionId === discussionId) {
      options.landAgain();
      return;
    }
    await options.open(discussionId);
  };
}
