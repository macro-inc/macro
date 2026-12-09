import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { DatabaseViewColumn } from '../core/database-view';
import { allRecordsView } from '../core/views';
import {
  createViewFailureNotifier,
  type DatabaseOpFailure,
} from '../core/write-failure';
import { DatabaseToolbar, type DatabaseToolbarProps } from './database-toolbar';

const allRecords = allRecordsView({ id: 'records', database_id: 'db' });
const makeView = (overrides: Partial<DatabaseView> = {}): DatabaseView => ({
  ...allRecords,
  id: 'view-a',
  name: 'View A',
  position: 'a0',
  ...overrides,
});

const columns: DatabaseViewColumn[] = [
  {
    id: 'company',
    name: 'Company',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
];

const contended: DatabaseOpFailure = {
  kind: 'ops',
  error: {
    code: 'CONTENDED',
    message: 'This pipeline is busy. Try again in a moment.',
    refusal: null,
  },
};

let menuStyles: HTMLStyleElement;
beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  if (!Element.prototype.scrollIntoView) {
    Element.prototype.scrollIntoView = vi.fn();
  }
  // Match the browser's computed animation default so closed menus and dialogs unmount.
  menuStyles = document.createElement('style');
  menuStyles.textContent =
    '[role=menu], [role=dialog], [data-closed] { animation-name: none; }';
  document.head.append(menuStyles);
});

afterEach(() => {
  cleanup();
  menuStyles.remove();
  vi.unstubAllGlobals();
});

function renderToolbar(options: {
  initialViews?: DatabaseView[];
  initialSelectedViewId?: string;
  onDeleteView?: DatabaseToolbarProps['onDeleteView'];
  onCreateView?: DatabaseToolbarProps['onCreateView'];
  onRenameView?: DatabaseToolbarProps['onRenameView'];
  onShowViewAs?: DatabaseToolbarProps['onShowViewAs'];
  onViewFailure?: (failure: DatabaseOpFailure) => void;
  restoreSelectionOnDeleteFailure?: boolean;
}) {
  const [views, setViews] = createSignal<DatabaseView[]>(
    options.initialViews ?? [makeView()]
  );
  const [selectedViewId, setSelectedViewId] = createSignal<string | undefined>(
    options.initialSelectedViewId
  );
  const currentView = () =>
    views().find((view) => view.id === selectedViewId()) ?? allRecords;
  const onDeleteView: DatabaseToolbarProps['onDeleteView'] =
    options.onDeleteView ?? (() => okAsync(undefined));
  const onCreateView: DatabaseToolbarProps['onCreateView'] =
    options.onCreateView ?? (() => okAsync(undefined));
  const onRenameView: DatabaseToolbarProps['onRenameView'] =
    options.onRenameView ?? (() => okAsync(undefined));
  const onShowViewAs: DatabaseToolbarProps['onShowViewAs'] =
    options.onShowViewAs ?? (() => okAsync(undefined));

  render(() => (
    <DatabaseToolbar
      columns={columns}
      views={views()}
      view={currentView()}
      selectedViewId={selectedViewId()}
      canEdit
      onSelectView={(id) => setSelectedViewId(id)}
      onChangeView={vi.fn()}
      onCreateView={onCreateView}
      onRenameView={onRenameView}
      onDeleteView={onDeleteView}
      onShowViewAs={onShowViewAs}
      onViewFailure={options.onViewFailure}
      restoreSelectionOnDeleteFailure={options.restoreSelectionOnDeleteFailure}
    />
  ));

  return { views, setViews, selectedViewId, setSelectedViewId };
}

async function deleteViewViaContextMenu(viewName: string) {
  const tab = await screen.findByRole('button', { name: viewName });
  fireEvent.contextMenu(tab, { clientX: 40, clientY: 20 });
  const deleteItem = await screen.findByRole('menuitem', {
    name: 'Delete view',
  });
  fireEvent(
    deleteItem,
    new MouseEvent('pointerup', { button: 0, bubbles: true })
  );
  await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
  const confirm = await screen.findByRole('button', {
    name: 'Delete view',
    hidden: true,
  });
  fireEvent.click(confirm);
  await waitFor(() => {
    expect(screen.queryByRole('dialog', { hidden: true })).toBeNull();
    expect(screen.queryByRole('menu', { hidden: true })).toBeNull();
  });
}

it('reports a busy view delete through the single failure handler without rendering a duplicate inline alert', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const failures: DatabaseOpFailure[] = [];
  const { selectedViewId } = renderToolbar({
    initialViews: [viewA],
    initialSelectedViewId: viewA.id,
    onDeleteView: () => errAsync(contended),
    onViewFailure: (failure) => failures.push(failure),
    restoreSelectionOnDeleteFailure: true,
  });

  await deleteViewViaContextMenu('View A');

  await waitFor(() => expect(failures).toEqual([contended]));
  expect(screen.queryByRole('alert')).toBeNull();
  expect(selectedViewId()).toBe(viewA.id);
});

it('keeps the existing inline error and caller-owned selection behavior when opt-in props are omitted', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  let clearSelection: (() => void) | undefined;
  const { selectedViewId, setSelectedViewId } = renderToolbar({
    initialViews: [viewA],
    initialSelectedViewId: viewA.id,
    onDeleteView: () => {
      clearSelection?.();
      return errAsync(contended);
    },
  });
  clearSelection = () => setSelectedViewId(undefined);

  await deleteViewViaContextMenu('View A');

  const alert = await screen.findByRole('alert');
  expect(alert.textContent).toBe('This view is busy. Try again in a moment.');
  expect(selectedViewId()).toBeUndefined();
});

it('keeps a view switch made while a failed view delete was in flight', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const viewB = makeView({ id: 'view-b', name: 'View B', position: 'a1' });
  const pending = Promise.withResolvers<void>();
  const failures: DatabaseOpFailure[] = [];
  const { selectedViewId } = renderToolbar({
    initialViews: [viewA, viewB],
    initialSelectedViewId: viewA.id,
    onDeleteView: () =>
      ResultAsync.fromSafePromise(pending.promise).andThen(() =>
        errAsync(contended)
      ),
    onViewFailure: (failure) => failures.push(failure),
    restoreSelectionOnDeleteFailure: true,
  });

  await deleteViewViaContextMenu('View A');
  // Optimistically leaves the deleting view before the server answers.
  expect(selectedViewId()).toBeUndefined();

  // User clicks View B while the delete is still in flight.
  fireEvent.click(await screen.findByRole('button', { name: 'View B' }));
  expect(selectedViewId()).toBe(viewB.id);

  pending.resolve();
  await waitFor(() => expect(failures).toEqual([contended]));
  expect(selectedViewId()).toBe(viewB.id);
});

it('keeps an explicit click on All records made while a failed view delete was in flight', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const pending = Promise.withResolvers<void>();
  const failures: DatabaseOpFailure[] = [];
  const { selectedViewId } = renderToolbar({
    initialViews: [viewA],
    initialSelectedViewId: viewA.id,
    onDeleteView: () =>
      ResultAsync.fromSafePromise(pending.promise).andThen(() =>
        errAsync(contended)
      ),
    onViewFailure: (failure) => failures.push(failure),
    restoreSelectionOnDeleteFailure: true,
  });

  await deleteViewViaContextMenu('View A');
  expect(selectedViewId()).toBeUndefined();

  // User explicitly clicks All records while the delete is in flight.
  fireEvent.click(await screen.findByRole('button', { name: 'All records' }));

  pending.resolve();
  await waitFor(() => expect(failures).toEqual([contended]));
  expect(selectedViewId()).toBeUndefined();
});

it('still restores selected view A when an unselected view B is deleted while A is pending', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const viewB = makeView({ id: 'view-b', name: 'View B', position: 'a1' });
  const pendingA = Promise.withResolvers<void>();
  const pendingB = Promise.withResolvers<void>();
  const failures: DatabaseOpFailure[] = [];
  const { selectedViewId } = renderToolbar({
    initialViews: [viewA, viewB],
    initialSelectedViewId: viewA.id,
    onDeleteView: (view) =>
      ResultAsync.fromSafePromise(
        view.id === viewA.id ? pendingA.promise : pendingB.promise
      ).andThen(() => errAsync(contended)),
    onViewFailure: (failure) => failures.push(failure),
    restoreSelectionOnDeleteFailure: true,
  });

  await deleteViewViaContextMenu('View A');
  expect(selectedViewId()).toBeUndefined();

  // Wait for the dialog to unmount, then delete unselected View B while A is still pending.
  await screen.findByRole('button', { name: 'View B' });
  await deleteViewViaContextMenu('View B');
  expect(selectedViewId()).toBeUndefined();

  pendingA.resolve();
  await waitFor(() => expect(failures).toHaveLength(1));
  expect(selectedViewId()).toBe(viewA.id);

  pendingB.resolve();
  await waitFor(() => expect(failures).toHaveLength(2));
  expect(selectedViewId()).toBe(viewA.id);
});

it('does not re-select a view whose delete failed because the view is already gone', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const notFound: DatabaseOpFailure = {
    kind: 'ops',
    error: { code: 'NOT_FOUND', message: 'Not found', refusal: null },
  };
  const failures: DatabaseOpFailure[] = [];
  const { selectedViewId } = renderToolbar({
    initialViews: [viewA],
    initialSelectedViewId: viewA.id,
    onDeleteView: () => errAsync(notFound),
    onViewFailure: (failure) => failures.push(failure),
    restoreSelectionOnDeleteFailure: true,
  });

  await deleteViewViaContextMenu('View A');

  await waitFor(() => expect(failures).toEqual([notFound]));
  expect(selectedViewId()).toBeUndefined();
});

it('keeps inline rename validation errors inline without firing the view failure toast', async () => {
  const viewA = makeView({ id: 'view-a', name: 'View A', position: 'a0' });
  const failures: DatabaseOpFailure[] = [];
  renderToolbar({
    initialViews: [viewA],
    initialSelectedViewId: viewA.id,
    onViewFailure: (failure) => failures.push(failure),
  });

  fireEvent.keyDown(screen.getByRole('button', { name: 'View A' }), {
    key: 'F2',
  });
  const input = await screen.findByLabelText('View name');
  fireEvent.input(input, { target: { value: '   ' } });
  const form = input.closest('form');
  expect(form).not.toBeNull();
  if (form) fireEvent.submit(form);

  const alert = await screen.findByRole('alert');
  expect(alert.textContent).toBe('Enter a view name.');
  expect(failures).toEqual([]);
});

it('replaces an open view failure toast in place across consecutive busy view actions', () => {
  const calls: Array<{ message: string; replace?: number }> = [];
  let nextId = 10;
  const notify = createViewFailureNotifier((message, options) => {
    calls.push({ message, replace: options?.replace });
    return options?.replace ?? nextId++;
  });

  notify(contended);
  notify(contended);

  expect(calls).toEqual([
    {
      message: 'This view is busy. Try again in a moment.',
      replace: undefined,
    },
    {
      message: 'This view is busy. Try again in a moment.',
      replace: 10,
    },
  ]);
});
