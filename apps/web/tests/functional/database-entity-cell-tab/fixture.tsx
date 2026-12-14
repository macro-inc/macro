import '../../../src/index.css';
import { GridCell } from '@app/features/database/components/grid-cell';
import type { DatabaseMention } from '@app/features/database/core/column-inference';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import type { GridCellEditorOptions } from '@app/features/database/core/grid-cell-editor';
import type { DatabaseRow } from '@app/features/database/core/table';
import { DatabaseTableView } from '@app/features/database/views/database-table-view';
import type { DatabaseMentionPickerProps } from '@app/features/database-shared/cell-editors';
import { DatabaseMentionLabel } from '@app/features/database-shared/database-mention-label';
import {
  type Accessor,
  createSignal,
  For,
  type JSX,
  onCleanup,
} from 'solid-js';
import { Portal, render } from 'solid-js/web';

const title: DatabaseViewColumn = {
  id: 'title',
  name: 'Title',
  dataType: 'STRING',
  isMultiSelect: false,
  options: [],
  writable: true,
};
const owner: DatabaseViewColumn = {
  id: 'owner',
  name: 'Owner',
  dataType: 'ENTITY',
  specificEntityType: 'USER',
  isMultiSelect: false,
  options: [],
  writable: true,
};
const notes: DatabaseViewColumn = { ...title, id: 'notes', name: 'Notes' };

const PEOPLE: DatabaseMention[] = [
  { id: 'ada', entityType: 'USER', label: 'Ada Lovelace' },
  { id: 'grace', entityType: 'USER', label: 'Grace Hopper' },
];

/**
 * Stands in for the app's mention menu, which needs its data services: like
 * it, it takes Tab on the document before the cell sees it, choosing the
 * first match of a typed search, and closes when focus leaves anything.
 */
function MentionMenu(props: DatabaseMentionPickerProps) {
  const matches = () =>
    PEOPLE.filter((person) =>
      person.label.toLowerCase().includes(props.search.trim().toLowerCase())
    );
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Tab' || !props.onLeave) return;
    event.preventDefault();
    event.stopPropagation();
    const direction = event.shiftKey ? -1 : 1;
    const chosen = props.search.trim() ? matches()[0] : undefined;
    if (chosen) props.onSelect(chosen, direction);
    else props.onLeave(direction);
  };
  const onFocusOut = () => props.onClose();
  document.addEventListener('keydown', onKeyDown, { capture: true });
  document.addEventListener('focusout', onFocusOut);
  onCleanup(() => {
    document.removeEventListener('keydown', onKeyDown, { capture: true });
    document.removeEventListener('focusout', onFocusOut);
  });
  return (
    <Portal>
      <ul aria-label="People" class="fixed top-40 left-4 border bg-panel p-1">
        <For each={matches()}>{(person) => <li>{person.label}</li>}</For>
      </ul>
    </Portal>
  );
}

const [rows, setRows] = createSignal<DatabaseRow[]>([
  {
    rowId: 'launch',
    cells: { title: 'Launch', owner: 'ada', notes: 'Draft' },
  },
]);
const setCell = (rowId: string, columnId: string, value: string | null) =>
  setRows((current) =>
    current.map((row) =>
      row.rowId === rowId
        ? { ...row, cells: { ...row.cells, [columnId]: value } }
        : row
    )
  );

function cell(
  row: Accessor<DatabaseRow>,
  column: Accessor<DatabaseViewColumn>,
  options?: GridCellEditorOptions
): JSX.Element {
  return (
    <GridCell
      {...options}
      column={column()}
      value={row().cells[column().id] ?? null}
      canEdit
      renderMentionValue={(id) => (
        <DatabaseMentionLabel
          name={PEOPLE.find((person) => person.id === id)?.label ?? id}
          entityType="USER"
          icon={<span />}
        />
      )}
      renderMentionPicker={(picker) => <MentionMenu {...picker} />}
      onMention={async (mention) => {
        setCell(row().rowId, column().id, mention.id);
        return true;
      }}
      onWrite={async (value) => {
        setCell(
          row().rowId,
          column().id,
          value === null ? null : String(value)
        );
        return true;
      }}
      onAddOption={async () => true}
    />
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing root');

render(
  () => (
    <div class="flex h-screen flex-col">
      <DatabaseTableView
        name="Projects"
        rows={rows()}
        columns={[title, owner, notes]}
        titleColumnId="title"
        sort={[]}
        widths={{ title: 160, owner: 200, notes: 160 }}
        canEdit
        pending={false}
        renderRowName={(row) => String(row().cells.title ?? '')}
        onOpen={() => {}}
        onSort={() => {}}
        renderCell={cell}
      />
    </div>
  ),
  root
);
