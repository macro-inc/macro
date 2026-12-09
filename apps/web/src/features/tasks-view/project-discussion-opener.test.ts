import { describe, expect, it } from 'vitest';
import type { ProjectSection } from '../projects/core/project';
import { projectDiscussionOpener } from './project-discussion-opener';

function pane(section: ProjectSection, discussionId?: string) {
  const opened: string[] = [];
  let landings = 0;
  const goTo = projectDiscussionOpener({
    shown: () => ({ section, discussionId }),
    open: async (id) => {
      opened.push(id);
    },
    landAgain: () => {
      landings += 1;
    },
  });
  return { goTo, opened, landings: () => landings };
}

describe('projectDiscussionOpener', () => {
  it('opens Overview at a message the pane does not show', async () => {
    const project = pane('tasks', 'earlier');
    await project.goTo({ section: 'overview', discussionId: 'comment' });

    expect(project.opened).toEqual(['comment']);
    expect(project.landings()).toBe(0);
  });

  it('lands again on the message the pane already shows', async () => {
    const project = pane('overview', 'comment');
    await project.goTo({ section: 'overview', discussionId: 'comment' });

    expect(project.opened).toEqual([]);
    expect(project.landings()).toBe(1);
  });

  it('leaves the pane alone when no message is named', async () => {
    const project = pane('tasks');
    await project.goTo({ section: 'overview' });

    expect(project.opened).toEqual([]);
    expect(project.landings()).toBe(0);
  });
});
