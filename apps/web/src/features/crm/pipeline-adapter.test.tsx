/** @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { type JSX, Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { useColumnMenu } from '../database/context/column-menu';
import { ColumnMenuDrawer } from '../database/views/mobile/column-menu-drawer';
import type { Pipeline } from './core/pipeline';
import { PipelineDatabaseEditor } from './pipeline-adapter';

const state = vi.hoisted(() => ({ crmAccess: true, touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => state.touch,
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => state.crmAccess,
}));
vi.mock('@service-storage/client', () => ({ storageServiceClient: {} }));
vi.mock('@app/preferences/use-preference', () => ({
  usePreference: () => [() => undefined, () => {}],
}));
vi.mock('./queries/pipeline-views', () => ({
  usePipelineTableQuery: () => ({ isPending: false, data: { views: [] } }),
  usePipelinePositionsQuery: () => ({ isPending: false, data: [] }),
  createPipelineViews: () => ({}),
}));
vi.mock('./queries/stage-requirements', () => ({
  useStageRequirements: () => ({
    query: { isPending: false, data: [] },
    save: async () => {},
  }),
}));
vi.mock('./views/add-pipeline-record', () => ({
  AddPipelineRecordDialog: () => <div role="dialog">New deal form</div>,
}));
vi.mock('./pipeline-record-mention', () => ({
  PipelineRecordMentionValue: (props: { id: string }) => (
    <span>pipeline name for {props.id}</span>
  ),
}));
vi.mock('../block-database/database-mentions', () => ({
  DatabaseLinkValue: () => null,
  DatabaseMentionPicker: () => null,
  DatabaseMentionValue: (props: { id: string }) => (
    <span>record preview for {props.id}</span>
  ),
  DatabaseTextEditor: () => null,
  DatabaseTextValue: () => null,
}));
vi.mock('../database/context/database', () => ({
  DatabaseProvider: (props: { children: JSX.Element }) => props.children,
  useDatabase: () => ({
    data: { rows: { columns: () => [], refresh: () => {} } },
  }),
}));
vi.mock('../database/components/database-toolbar', () => ({
  DatabaseToolbar: (props: { actions: JSX.Element }) => (
    <div role="toolbar">{props.actions}</div>
  ),
}));
// The shared records view, reduced to what the pipeline hands it.
vi.mock('../database/views/database-records', () => ({
  DatabaseRecords: (props: {
    renderToolbar: (actions: unknown) => JSX.Element;
    onComposeRecord?: (values: Record<string, unknown>) => void;
    renderMentionValue: (id: string, entityType: string) => JSX.Element;
  }) => (
    <>
      {props.renderToolbar({
        createRecord: async () => {},
        createRow: async () => true,
      })}
      <Show when={props.onComposeRecord}>
        {(compose) => (
          <button type="button" onClick={() => compose()({})}>
            Add card to column
          </button>
        )}
      </Show>
      {props.renderMentionValue('company-1', 'COMPANY')}
      {props.renderMentionValue('contact-1', 'CONTACT')}
      <ColumnMenuHost />
    </>
  ),
}));
// What a column header draws its menu with: a sheet a host supplies, else the dropdown.
function ColumnMenuHost() {
  const sheet = useColumnMenu();
  return (
    <output aria-label="Column menu">
      {sheet === ColumnMenuDrawer ? 'sheet' : sheet ? 'other' : 'dropdown'}
    </output>
  );
}

afterEach(() => {
  cleanup();
  state.crmAccess = true;
  state.touch = false;
});

const pipeline: Pipeline = {
  id: 'deals',
  teamId: 'team',
  name: 'Deals',
  userId: 'macro|owner@example.com',
  recordType: 'company',
  databaseId: 'database',
  tableId: 'table',
  primaryColumnId: 'company',
  sharing: 'private',
  grant: 'edit',
  createdAt: '2026-11-30T00:00:00Z',
  trashedAt: null,
};

function renderEditor() {
  render(() => (
    <QueryClientProvider client={new QueryClient()}>
      <PipelineDatabaseEditor pipeline={pipeline} />
    </QueryClientProvider>
  ));
}

it('offers Add deal to an editor with CRM access', () => {
  renderEditor();
  fireEvent.click(screen.getByRole('button', { name: 'Add deal' }));
  expect(screen.getByRole('dialog').textContent).toBe('New deal form');
  expect(
    screen.getByRole('button', { name: 'Add card to column' })
  ).toBeTruthy();
});

it('withholds Add deal from an editor whose CRM access is off', () => {
  state.crmAccess = false;
  renderEditor();
  expect(screen.queryByRole('button', { name: 'Add deal' })).toBeNull();
  expect(
    screen.queryByRole('button', { name: 'Add card to column' })
  ).toBeNull();
  expect(
    screen.getByRole('button', { name: 'Stage requirements' })
  ).toBeTruthy();
});

it('names the tracked records through the pipeline and other references as usual', () => {
  state.crmAccess = false;
  renderEditor();
  expect(screen.getByText('pipeline name for company-1')).toBeTruthy();
  expect(screen.getByText('record preview for contact-1')).toBeTruthy();
});

it('opens a column menu as the database page sheet on touch, where Change type has room', () => {
  state.touch = true;
  renderEditor();
  expect(screen.getByRole('status', { name: 'Column menu' }).textContent).toBe(
    'sheet'
  );
});

it('keeps the dropdown column menu on desktop', () => {
  renderEditor();
  expect(screen.getByRole('status', { name: 'Column menu' }).textContent).toBe(
    'dropdown'
  );
});
