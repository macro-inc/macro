import { cleanup, render } from '@solidjs/testing-library';
import {
  type ComponentProps,
  createEffect,
  createSignal,
  type JSX,
} from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectDetail } from './project-detail';

const detail = vi.hoisted(() => ({
  props: [] as ComponentProps<typeof ProjectDetail>[],
  sections: [] as string[],
}));

vi.mock('@components/app/side-panel', () => ({
  SidePanel: { Root: (props: { children: JSX.Element }) => props.children },
}));
// The project detail has its own tests; this records what the host gives it.
vi.mock('./project-detail', () => ({
  ProjectDetail: (props: ComponentProps<typeof ProjectDetail>) => {
    detail.props.push(props);
    createEffect(() => detail.sections.push(props.route.section));
    return <div data-testid="project" />;
  },
}));

const { ProjectEntityDetail } = await import('./project-entity-detail');

afterEach(() => {
  cleanup();
  detail.props.length = 0;
  detail.sections.length = 0;
});

it('gives the project detail the host’s route, place and actions, and follows its section', () => {
  const onSectionChange = vi.fn();
  const onDelete = vi.fn();
  const [section, setSection] = createSignal<'overview' | 'tasks'>('overview');
  render(() => (
    <ProjectEntityDetail
      projectId="project-1"
      navigationRequest={3}
      section={section()}
      discussionId="message-1"
      breadcrumbOrder={1}
      onSectionChange={onSectionChange}
      onDelete={onDelete}
    />
  ));

  const [props] = detail.props;
  expect(props.route).toEqual({
    id: 'project-1',
    section: 'overview',
    discussionId: 'message-1',
  });
  expect(props.navigationRequest).toBe(3);
  expect(props.breadcrumb).toEqual({
    entry: {
      value: 'initiative:project-1',
      data: { type: 'initiative', id: 'project-1' },
    },
    order: 1,
  });

  setSection('tasks');
  expect(detail.sections).toEqual(['overview', 'tasks']);
  expect(detail.props).toHaveLength(1);

  props.onSectionChange?.('files');
  props.onDelete?.();
  expect(onSectionChange).toHaveBeenCalledWith('files');
  expect(onDelete).toHaveBeenCalledOnce();
});
