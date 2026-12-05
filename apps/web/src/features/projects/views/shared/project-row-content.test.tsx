import { cleanup, render, screen } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectRow } from '../../context/projects-context';
import { ProjectRowName } from './project-row-content';

// The row's own markup is under test; its icon, progress and editors are not.
vi.mock('@core/component/EntityIcon', () => ({ EntityIcon: () => null }));
vi.mock('../../components/project-progress', () => ({
  ProjectProgress: () => null,
}));
vi.mock('@entity', () => ({}));
vi.mock('@entity/extractors-property', () => ({}));
vi.mock('@property/component/ListPropertyValue', () => ({}));
vi.mock('@property/context/PropertiesContext', () => ({}));
vi.mock('@property/editors/popover/start-due-editor-for', () => ({}));
vi.mock('@property/tags/EntityRowTags', () => ({
  EntityRowTags: () => (
    <button type="button" aria-label="Edit tags">
      tags
    </button>
  ),
}));
vi.mock('@property/tags/useSoupResolvedTags', () => ({
  useSoupResolvedTags: () => () =>
    ['ENG', 'OPS', 'QA', 'SRE'].map((label) => ({
      optionId: label.toLowerCase(),
      label,
    })),
}));
vi.mock('@property/tags/TagDot', () => ({ TagDot: () => null }));
vi.mock('@property/tags/useDocTags', () => ({}));
vi.mock('@ui', () => ({
  Badge: (props: { children: JSX.Element }) => <span>{props.children}</span>,
  Tooltip: (props: { children: JSX.Element }) => <>{props.children}</>,
}));

afterEach(cleanup);

const row = (access: 'view' | 'edit'): ProjectRow => ({
  project: { id: 'launch', name: 'Launch', updatedAt: '', access },
  properties: [],
  tagProperties: [],
});

it('shows a read-only viewer the tags without a picker that would edit them', () => {
  render(() => <ProjectRowName row={row('view')} maxTags={3} />);
  expect(screen.getByText('ENG')).toBeTruthy();
  expect(screen.getByText('QA')).toBeTruthy();
  expect(screen.queryByText('SRE')).toBeNull();
  expect(screen.getByText('+1 tag')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Edit tags' })).toBeNull();
});

it('lets an editor change the tags from the row', () => {
  render(() => <ProjectRowName row={row('edit')} maxTags={3} />);
  expect(screen.getByRole('button', { name: 'Edit tags' })).toBeTruthy();
});
