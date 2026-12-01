import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ProjectReferencesSource } from '../../context/projects-context';
import type { ProjectReference } from '../../core/project-reference';
import { ProjectReferencedBy } from './project-referenced-by';

vi.mock('@components/app/side-panel', () => ({
  SidePanel: {
    Section: (props: { title: string; children: JSX.Element }) => (
      <section aria-label={props.title}>{props.children}</section>
    ),
  },
}));
afterEach(cleanup);

// The CRM host's naming: the record's own name, or the one its pipeline
// grants a viewer who can't open the record (`undefined` while pending).
const NAMES: Record<string, string | undefined> = {
  'pipeline-sales/company-northwind': 'Northwind Studio',
};
const recordDisplay: ProjectReferencesSource['recordDisplay'] = (
  pipelineId,
  record
) => ({
  name: () => NAMES[`${pipelineId()}/${record().id}`],
  icon: () => <span />,
});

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
  render(() => (
    <ProjectReferencedBy
      source={{
        references,
        open,
        failed: () => false,
        retry: vi.fn(),
        recordDisplay,
      }}
    />
  ));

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
      source={{
        references: () => [untitled],
        open: vi.fn(),
        failed: () => false,
        retry: vi.fn(),
        recordDisplay,
      }}
    />
  ));
  expect(screen.getByRole('button').textContent).toBe(
    'Untitled rowProduction tracker'
  );
});

it('says when the list could not be read, and reads it again on Retry', () => {
  const [failed, setFailed] = createSignal(true);
  const [references, setReferences] = createSignal<ProjectReference[]>([]);
  const retry = vi.fn(() => {
    setFailed(false);
    setReferences([deal]);
  });
  render(() => (
    <ProjectReferencedBy
      source={{ references, failed, retry, open: vi.fn(), recordDisplay }}
    />
  ));
  expect(screen.getByRole('alert').textContent).toContain(
    "Couldn't load what references this project."
  );
  fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  expect(retry).toHaveBeenCalledOnce();
  expect(screen.queryByRole('alert')).toBeNull();
  expect(
    screen
      .getByRole('region', { name: 'Referenced by' })
      .querySelectorAll('[data-row-id]')
  ).toHaveLength(1);
});

it('names a deal through its own pipeline, and says so while that name loads', () => {
  const pending: ProjectReference = {
    ...deal,
    rowId: 'row-pending',
    pipelineId: 'pipeline-partners',
  };
  render(() => (
    <ProjectReferencedBy
      source={{
        references: () => [deal, pending],
        open: vi.fn(),
        failed: () => false,
        retry: vi.fn(),
        recordDisplay,
      }}
    />
  ));
  const rows = screen
    .getByRole('region', { name: 'Referenced by' })
    .querySelectorAll('[role="button"]');
  expect([...rows].map((row) => row.textContent)).toEqual([
    'Northwind StudioSales Pipeline',
    'Loading…Sales Pipeline',
  ]);
});
