import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectReference } from '../../core/project-reference';
import { ProjectReferencedBy } from './project-referenced-by';

vi.mock('@components/app/side-panel', () => ({
  SidePanel: {
    Section: (props: { title: string; children: JSX.Element }) => (
      <section aria-label={props.title}>{props.children}</section>
    ),
  },
}));
vi.mock('@property/hooks/usePropertyEntityDisplay', () => ({
  usePropertyEntityDisplay: (id: () => string) => ({
    name: () => (id() === 'company-northwind' ? 'Northwind Studio' : ''),
    icon: () => <span />,
  }),
}));
afterEach(cleanup);

const deal: ProjectReference = {
  kind: 'pipeline_row',
  rowId: 'row-deal',
  pipelineId: 'pipeline-sales',
  containerName: 'Sales Pipeline',
  record: { type: 'company', id: 'company-northwind' },
};
const shotList: ProjectReference = {
  kind: 'database_row',
  rowId: 'row-shot-list',
  databaseId: 'database-production',
  tableId: 'table-shots',
  containerName: 'Production tracker',
  title: 'Lookbook shot list',
};

it('lists the rows naming the project only while there are some', () => {
  const [references, setReferences] = createSignal<ProjectReference[]>([]);
  const open = vi.fn();
  render(() => <ProjectReferencedBy source={{ references, open }} />);

  // A project nothing references has no section at all.
  expect(screen.queryByRole('region', { name: 'Referenced by' })).toBeNull();

  setReferences([deal, shotList]);
  const section = screen.getByRole('region', { name: 'Referenced by' });
  const rows = section.querySelectorAll('[role="button"]');
  expect([...rows].map((row) => row.textContent)).toEqual([
    'Northwind StudioSales Pipeline',
    'Lookbook shot listProduction tracker',
  ]);

  fireEvent.click(rows[0]);
  fireEvent.click(rows[1], { shiftKey: true });
  fireEvent.keyDown(rows[1], { key: 'Enter' });
  expect(open.mock.calls).toEqual([
    [deal, false],
    [shotList, true],
    [shotList, false],
  ]);

  setReferences([deal]);
  expect(
    screen
      .getByRole('region', { name: 'Referenced by' })
      .querySelectorAll('[role="button"]')
  ).toHaveLength(1);

  // The deal's Project was cleared: the section goes with its last row.
  setReferences([]);
  expect(screen.queryByRole('region', { name: 'Referenced by' })).toBeNull();
});

it('names an untitled row', () => {
  const untitled: ProjectReference = { ...shotList, title: undefined };
  render(() => (
    <ProjectReferencedBy
      source={{ references: () => [untitled], open: vi.fn() }}
    />
  ));
  expect(screen.getByRole('button').textContent).toBe(
    'Untitled rowProduction tracker'
  );
});
