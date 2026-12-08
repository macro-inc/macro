import { describe, expect, it, vi } from 'vitest';
import { assignProjectTasks } from './assignment';
import { projectMenuGroups } from './project-menu';

const surface = {
  splits: true,
  tabs: false,
  share: true,
  status: true,
  priority: true,
};

describe('projectMenuGroups', () => {
  it('offers every action to a single owned project', () => {
    expect(projectMenuGroups([{ access: 'owner' }], surface)).toEqual([
      ['open-in-split'],
      ['rename', 'status', 'priority'],
      ['copy-link', 'copy-id', 'share'],
      ['delete'],
    ]);
  });

  it('lets editors change but not delete a project', () => {
    expect(projectMenuGroups([{ access: 'edit' }], surface)).toEqual([
      ['open-in-split'],
      ['rename', 'status', 'priority'],
      ['copy-link', 'copy-id', 'share'],
    ]);
  });

  it.each(['view', 'comment', undefined] as const)(
    'keeps %s access to navigation and links',
    (access) => {
      expect(projectMenuGroups([{ access }], surface)).toEqual([
        ['open-in-split'],
        ['copy-link', 'copy-id', 'share'],
      ]);
    }
  );

  it('limits a selection to actions every project allows', () => {
    expect(
      projectMenuGroups([{ access: 'owner' }, { access: 'owner' }], surface)
    ).toEqual([['status', 'priority'], ['delete']]);
    expect(
      projectMenuGroups([{ access: 'owner' }, { access: 'edit' }], surface)
    ).toEqual([['status', 'priority']]);
    expect(
      projectMenuGroups([{ access: 'owner' }, { access: 'view' }], surface)
    ).toEqual([]);
  });

  it('offers a new tab beside a new split for one project', () => {
    const tabs = { ...surface, tabs: true };
    expect(projectMenuGroups([{ access: 'view' }], tabs)).toEqual([
      ['open-in-split', 'open-in-tab'],
      ['copy-link', 'copy-id', 'share'],
    ]);
    expect(
      projectMenuGroups([{ access: 'view' }, { access: 'view' }], tabs)
    ).toEqual([]);
  });

  it('lets any access favorite one project or a selection', () => {
    const favorite = { ...surface, favorite: true };
    expect(projectMenuGroups([{ access: 'view' }], favorite)).toEqual([
      ['open-in-split'],
      ['favorite', 'copy-link', 'copy-id', 'share'],
    ]);
    expect(
      projectMenuGroups([{ access: 'owner' }, { access: 'view' }], favorite)
    ).toEqual([['favorite']]);
  });

  it('omits entries the surface cannot offer without leaving empty groups', () => {
    const limited = {
      splits: false,
      tabs: false,
      share: false,
      status: false,
      priority: false,
    };
    expect(projectMenuGroups([{ access: 'view' }], limited)).toEqual([
      ['copy-link', 'copy-id'],
    ]);
    expect(
      projectMenuGroups([{ access: 'owner' }, { access: 'owner' }], limited)
    ).toEqual([['delete']]);
    expect(
      projectMenuGroups([{ access: 'edit' }], { ...limited, priority: true })
    ).toEqual([
      ['rename', 'priority'],
      ['copy-link', 'copy-id'],
    ]);
  });
});

describe('project task assignment', () => {
  it('sets each unique task once and keeps successes when some fail', async () => {
    const tasks = Array.from({ length: 30 }, (_, index) => `task-${index}`);
    const setProject = vi.fn(async (taskId: string) => {
      if (taskId === 'task-27') throw new Error('access changed');
    });
    const results = await assignProjectTasks(setProject, 'initiative', [
      ...tasks,
      tasks[0],
    ]);
    expect(setProject).toHaveBeenCalledTimes(30);
    expect(setProject).toHaveBeenCalledWith('task-0', 'initiative');
    expect(
      results.filter((result) => result.error).map((result) => result.taskId)
    ).toEqual(['task-27']);
    expect(results).toHaveLength(30);
  });

  it('clears the project and reports per-task removal failures', async () => {
    const setProject = vi.fn(async (id: string) => {
      if (id === 'locked') throw new Error('forbidden');
    });
    const results = await assignProjectTasks(setProject, undefined, [
      'editable',
      'locked',
    ]);
    expect(setProject).toHaveBeenCalledWith('editable', undefined);
    expect(results[0]).toEqual({ taskId: 'editable', error: undefined });
    expect(results[1].error).toBeTruthy();
  });
});
