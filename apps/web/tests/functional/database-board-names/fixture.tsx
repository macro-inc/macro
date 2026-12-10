import '../../../src/index.css';
import { DatabaseBoard } from '@app/features/database/components/database-board';
import { DatabaseMentionLabel } from '@app/features/database/components/database-mention-label';
import { GridCell } from '@app/features/database/components/grid-cell';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import { render } from 'solid-js/web';

const owner: DatabaseViewColumn = {
  id: 'owner',
  name: 'Owner',
  dataType: 'ENTITY',
  specificEntityType: 'USER',
  isMultiSelect: false,
  options: [],
  writable: true,
  primary: true,
};

const stage: DatabaseViewColumn = {
  id: 'stage',
  name: 'Stage',
  dataType: 'SELECT_STRING',
  isMultiSelect: false,
  options: [
    { id: 'todo', label: 'To do', color: null },
    { id: 'done', label: 'Done', color: null },
  ],
  writable: true,
};

/** A person without a photo, whose avatar shows their initials. */
function Person() {
  return (
    <DatabaseMentionLabel
      name="Ada Lovelace"
      entityType="USER"
      icon={<span class="text-[8px]">AL</span>}
    />
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing root');

render(
  () => (
    <div class="flex h-screen">
      <DatabaseBoard
        rows={[{ rowId: 'ada', cells: { owner: 'ada', stage: 'todo' } }]}
        columns={[owner, stage]}
        groupColumn={stage}
        board={{
          lanes: [
            {
              key: { kind: 'option', id: 'todo' },
              hidden: false,
              cards: ['ada'],
            },
            { key: { kind: 'option', id: 'done' }, hidden: false, cards: [] },
          ],
        }}
        layout={{
          kind: 'board',
          title: 'owner',
          groupBy: 'stage',
          lanes: [],
          cardFields: [],
          hideEmptyLanes: false,
        }}
        canEdit
        rowPending={() => false}
        onOpen={() => {}}
        onMove={() => {}}
        onCreate={async () => true}
        renderMentionValue={() => <Person />}
        renderCell={(row, column, options) => (
          <GridCell
            {...options}
            column={column()}
            value={row().cells[column().id]}
            canEdit
            renderMentionValue={() => <Person />}
            onWrite={async () => true}
            onAddOption={async () => true}
          />
        )}
      />
    </div>
  ),
  root
);
