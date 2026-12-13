import { createStore } from 'solid-js/store';
import { describe, expect, it } from 'vitest';
import type { TasksViewState } from '../types';
import {
  isTaskTreeCollapsed,
  setTaskTreeDepth,
  setTaskTreeExpanded,
  TASK_TREE_DEPTH_ALL,
} from './task-tree-expansion';

function expansion(treeDepth?: number) {
  const [state, setState] = createStore<TasksViewState>({
    layout: 'tree',
    tab: 'team-tasks',
    search: '',
    groupBy: 'none',
    sort: [],
    facets: {},
    collapsedGroupIds: [],
    collapsedTaskIds: [],
    expandedTaskIds: [],
    treeDepth,
    collapsedSidebarSectionIds: [],
  });
  return {
    state,
    setState,
    collapsed: (taskId: string, depth: number) =>
      isTaskTreeCollapsed(state, taskId, depth),
  };
}

describe('task tree expansion', () => {
  it('opens only the top level by default', () => {
    const tree = expansion();
    expect(tree.collapsed('top', 0)).toBe(false);
    expect(tree.collapsed('child', 1)).toBe(true);
    expect(tree.collapsed('grandchild', 2)).toBe(true);
  });

  it('opens as many levels as the depth', () => {
    const tree = expansion(2);
    expect(tree.collapsed('child', 1)).toBe(false);
    expect(tree.collapsed('grandchild', 2)).toBe(true);
    expect(expansion(TASK_TREE_DEPTH_ALL).collapsed('deep', 40)).toBe(false);
  });

  it('keeps a task opened by hand open past the depth', () => {
    const tree = expansion();
    setTaskTreeExpanded(tree.setState, 'child', true);
    expect(tree.collapsed('child', 1)).toBe(false);
    expect(tree.collapsed('other', 1)).toBe(true);
  });

  it('keeps a task closed by hand closed above the depth', () => {
    const tree = expansion();
    setTaskTreeExpanded(tree.setState, 'top', false);
    expect(tree.collapsed('top', 0)).toBe(true);
    setTaskTreeExpanded(tree.setState, 'top', true);
    expect(tree.collapsed('top', 0)).toBe(false);
  });

  it('forgets the hand-made opens and closes when the depth changes', () => {
    const tree = expansion();
    setTaskTreeExpanded(tree.setState, 'top', false);
    setTaskTreeExpanded(tree.setState, 'child', true);
    setTaskTreeDepth(tree.setState, 2);
    expect(tree.collapsed('top', 0)).toBe(false);
    expect(tree.collapsed('child', 1)).toBe(false);
    expect(tree.collapsed('grandchild', 2)).toBe(true);
    expect(tree.state).toMatchObject({
      collapsedTaskIds: [],
      expandedTaskIds: [],
      treeDepth: 2,
    });
  });
});
