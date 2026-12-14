import { createLivePreviewBatcher } from '@queries/preview/live-batcher';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, For, onCleanup } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { DatabaseMentionPickerProps } from '../../database-shared/cell-editors';
import { DatabaseMentionLabel } from '../../database-shared/database-mention-label';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../core/database-view';
import { GridCell, GridCellPreview } from './grid-cell';

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it.each(['live', 'deferred'])(
  'resolves ordered multi-entity values and isolates invalid references in %s cells',
  (surface) => {
    const Cell = surface === 'live' ? GridCell : GridCellPreview;
    const [value, setValue] = createSignal<DatabaseCellValue>(
      '["contact-2",null,"contact-1",12,{}," ","missing"]'
    );
    const [type, setType] =
      createSignal<DatabaseViewColumn['specificEntityType']>('CONTACT');
    const [resolve, setResolve] = createSignal(true);
    const names = new Map([
      ['CONTACT:contact-2', 'Second contact'],
      ['CONTACT:contact-1', 'First contact'],
      ['COMPANY:company-1', 'First company'],
      ['USER:company-1', 'First person'],
    ]);
    const write = vi.fn(async () => true);
    const { container } = render(() => (
      <Cell
        column={{
          id: 'references',
          name: 'References',
          dataType: 'ENTITY',
          specificEntityType: type(),
          options: [],
          isMultiSelect: true,
          writable: true,
        }}
        value={value()}
        canEdit
        onWrite={write}
        onAddOption={write}
        renderMentionValue={
          resolve()
            ? (id, entityType) => (
                <DatabaseMentionLabel
                  name={names.get(`${entityType}:${id}`) ?? ''}
                  entityType={entityType}
                  icon={null}
                />
              )
            : undefined
        }
      />
    ));
    const displayedNames = () =>
      Array.from(
        container.querySelectorAll('[data-database-mention-label]'),
        (label) => label.textContent
      );

    expect(displayedNames()).toEqual([
      'Second contact',
      'First contact',
      'Contact',
    ]);
    setType('COMPANY');
    setValue('["company-1"]');
    expect(displayedNames()).toEqual(['First company']);
    setType('USER');
    expect(displayedNames()).toEqual(['First person']);
    setValue('company-1');
    expect(displayedNames()).toEqual(['First person']);
    setValue('[]');
    expect(displayedNames()).toEqual([]);
    setValue('["company-1"');
    expect(displayedNames()).toEqual([]);

    setValue('["company-1","company-2"]');
    setType(undefined);
    expect(screen.queryByText('company-1, company-2')).not.toBeNull();
    setType('COMPANY');
    setResolve(false);
    expect(screen.queryByText('company-1, company-2')).not.toBeNull();
  }
);

it('keeps resolved multi-entity cells readable and out of the edit and clear paths', () => {
  const write = vi.fn(async () => true);
  const picker = vi.fn(() => null);
  const [value, setValue] = createSignal('["initiative-1","initiative-2"]');
  render(() => (
    <GridCell
      column={{
        id: 'projects',
        name: 'Projects',
        dataType: 'ENTITY',
        specificEntityType: 'INITIATIVE',
        options: [],
        isMultiSelect: true,
        writable: true,
      }}
      value={value()}
      canEdit
      onWrite={write}
      onAddOption={write}
      onMention={write}
      renderMentionPicker={picker}
      renderMentionValue={(id) => (
        <span>
          {id === 'initiative-1' ? 'First project' : 'Second project'}
        </span>
      )}
    />
  ));
  const cell = screen.getByRole('button', {
    name: 'Projects: First project Second project',
  });
  expect(cell.getAttribute('title')).toBeNull();
  expect(cell.getAttribute('aria-readonly')).toBe('true');
  fireEvent.click(cell);
  for (const key of ['Enter', 'F2', 'a', 'Backspace', 'Delete']) {
    fireEvent.keyDown(cell, { key });
  }
  expect(screen.queryByRole('textbox')).toBeNull();
  setValue('[]');
  expect(screen.getByRole('button', { name: 'Projects: Empty' })).toBe(cell);
  fireEvent.keyDown(cell, { key: 'Delete' });
  expect(picker).not.toHaveBeenCalled();
  expect(write).not.toHaveBeenCalled();
});

it('leaves the scalar deferred preview lookup until the live cell mounts', () => {
  const resolve = vi.fn(() => <span>First company</span>);
  render(() => (
    <GridCellPreview
      column={{
        id: 'company',
        name: 'Company',
        dataType: 'ENTITY',
        specificEntityType: 'COMPANY',
        options: [],
        isMultiSelect: false,
        writable: true,
      }}
      value="company-1"
      canEdit
      renderMentionValue={resolve}
    />
  ));
  expect(resolve).not.toHaveBeenCalled();
  expect(screen.queryByText('company-1')).toBeNull();
});

it('keeps the current company preview mounted while searching and cancelling its picker', async () => {
  let mounts = 0;
  let disposals = 0;
  let picker: DatabaseMentionPickerProps | undefined;
  const write = vi.fn(async () => true);
  function Preview() {
    mounts++;
    onCleanup(() => disposals++);
    return <span data-testid="company-preview">Northstar</span>;
  }
  render(() => (
    <GridCell
      column={{
        id: 'company',
        name: 'Company',
        dataType: 'ENTITY',
        specificEntityType: 'COMPANY',
        options: [],
        isMultiSelect: false,
        writable: true,
      }}
      value="company-1"
      canEdit
      onWrite={write}
      onAddOption={write}
      onMention={write}
      renderMentionValue={() => <Preview />}
      renderMentionPicker={(props) => {
        picker = props;
        return null;
      }}
    />
  ));
  const original = screen.getByTestId('company-preview');
  for (let round = 0; round < 2; round++) {
    const trigger = screen.getByRole('button', { name: 'Company: Northstar' });
    fireEvent.click(trigger);
    const editor = screen.getByRole('textbox', {
      name: 'Edit Company',
    }) as HTMLInputElement;
    expect(screen.getByTestId('company-preview')).toBe(original);
    expect(disposals).toBe(0);
    expect(editor.value).toBe('@');
    expect(document.activeElement).toBe(editor);
    fireEvent.input(editor, { target: { value: '@new company' } });
    expect(picker?.search).toBe('new company');
    fireEvent.keyDown(editor, { key: 'Escape' });
    await waitFor(() => expect(document.activeElement).toBe(trigger));
    expect(screen.getByTestId('company-preview')).toBe(original);
  }
  expect(mounts).toBe(1);
  expect(write).not.toHaveBeenCalled();
});

it('retains a company preview when refreshed row objects still reference the same company', () => {
  const column: DatabaseViewColumn = {
    id: 'company',
    name: 'Company',
    dataType: 'ENTITY',
    specificEntityType: 'COMPANY',
    options: [],
    isMultiSelect: false,
    writable: true,
  };
  const [row, setRow] = createSignal({ company: 'company-1' });
  let mounts = 0;
  let disposals = 0;
  function Preview(props: { id: string }) {
    mounts++;
    onCleanup(() => disposals++);
    return <span data-testid="company-preview">{props.id}</span>;
  }
  render(() => (
    <GridCell
      column={column}
      value={row().company}
      canEdit
      onWrite={vi.fn(async () => true)}
      onAddOption={vi.fn(async () => true)}
      renderMentionValue={(id) => <Preview id={id} />}
    />
  ));
  const original = screen.getByTestId('company-preview');
  expect(mounts).toBe(1);
  setRow({ company: 'company-1' });
  expect(screen.getByTestId('company-preview')).toBe(original);
  expect(mounts).toBe(1);
  expect(disposals).toBe(0);
  setRow({ company: 'company-2' });
  expect(screen.getByTestId('company-preview').textContent).toBe('company-2');
});

it('keeps multiple preview batches and duplicate references across row refreshes', () => {
  vi.useFakeTimers();
  const column: DatabaseViewColumn = {
    id: 'company',
    name: 'Company',
    dataType: 'ENTITY',
    specificEntityType: 'COMPANY',
    options: [],
    isMultiSelect: false,
    writable: true,
  };
  const initial = Array.from({ length: 123 }, (_, index) => ({
    company: `company-${index % 103}`,
  }));
  const [rows, setRows] = createSignal(initial);
  const start = vi.fn((items: string[]) => ({
    value: items,
    dispose: vi.fn(),
  }));
  const batcher = createLivePreviewBatcher({ start });
  let mounts = 0;
  function Preview(props: { id: string }) {
    mounts++;
    const [batch, setBatch] = createSignal<string[]>();
    const subscription = batcher.acquire(props.id, props.id, setBatch);
    onCleanup(subscription.dispose);
    return <span>{batch()?.includes(props.id) ? props.id : 'Loading...'}</span>;
  }
  render(() => (
    <For each={initial}>
      {(_, index) => (
        <GridCell
          column={column}
          value={rows()[index()].company}
          canEdit
          onWrite={vi.fn(async () => true)}
          onAddOption={vi.fn(async () => true)}
          renderMentionValue={(id) => <Preview id={id} />}
        />
      )}
    </For>
  ));
  vi.advanceTimersByTime(30);
  expect(start.mock.calls.map(([items]) => items.length)).toEqual([50, 50, 3]);
  for (let refresh = 0; refresh < 5; refresh++) {
    setRows((previous) => previous.map((row) => ({ ...row })));
    vi.advanceTimersByTime(30);
  }
  expect(start).toHaveBeenCalledTimes(3);
  expect(mounts).toBe(123);
});
