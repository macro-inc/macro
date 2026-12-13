import '@fontsource-variable/inter';
import '../../../src/index.css';
import { okAsync } from 'neverthrow';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CellMentionEditor } from '../../../src/components/cell-text-editor/CellMentionEditor';
import { AddColumnButton } from '../../../src/features/database/components/add-column-button';
import { CompactTableMessage } from '../../../src/features/database/components/compact-table-message';
import type { DatabaseCellPresence } from '../../../src/features/database/components/database-table';
import { GridCell } from '../../../src/features/database/components/grid-cell';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import type { DatabaseRow } from '../../../src/features/database/core/table';
import { DatabaseTableView } from '../../../src/features/database/views/database-table-view';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

/**
 * The production grid with the app's styles, so remote presence can be
 * measured and screenshotted without a signed-in app. Tests drive the
 * collaborators through `window.setRemoteUsers`.
 */
const params = new URLSearchParams(location.search);
const MODE = params.get('mode');
const SHIFT_OPEN_TITLE = MODE === 'shift-open-title';
// `?wrap=1` wraps every text column, as a saved view does unless told not to.
const WRAP = params.get('wrap') === '1';
// `?longRow=` puts the note that wraps on another row than the fourth.
const LONG_ROW = Number(params.get('longRow') ?? 3);
// `?tags=1` adds a Tags column whose pills wrap onto more lines on that row,
// so it is taller without any text wrapping.
const TAGS = params.get('tags') === '1';
const ORDINARY_MENTION = MODE === 'ordinary-mention';
// The compact table a document embeds, between two paragraphs.
const COMPACT = MODE === 'compact';
const CAN_EDIT = !params.has('readonly');

function titleColumnConfig(): DatabaseViewColumn {
  if (SHIFT_OPEN_TITLE) {
    return {
      id: 'title',
      name: 'Company',
      dataType: 'ENTITY',
      specificEntityType: 'COMPANY',
      options: [],
      isMultiSelect: false,
      writable: true,
    };
  }
  if (ORDINARY_MENTION) {
    return {
      id: 'title',
      name: 'Document',
      dataType: 'ENTITY',
      specificEntityType: 'DOCUMENT',
      options: [],
      isMultiSelect: false,
      writable: true,
    };
  }
  return {
    id: 'title',
    name: 'Title',
    dataType: 'STRING',
    options: [],
    isMultiSelect: false,
    writable: true,
  };
}

const title = titleColumnConfig();
const COLUMNS: DatabaseViewColumn[] = [
  title,
  {
    id: 'owner',
    name: 'Owner',
    dataType: 'STRING',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
  {
    id: 'notes',
    name: 'Notes',
    dataType: 'STRING',
    options: [],
    isMultiSelect: false,
    writable: true,
  },
];
const TAG_LABELS = [
  'Renewal',
  'Expansion',
  'Pilot',
  'Security review',
  'Legal',
];
if (TAGS)
  COLUMNS.push({
    id: 'tags',
    name: 'Tags',
    dataType: 'SELECT_STRING',
    options: TAG_LABELS.map((label) => ({ id: label, label, color: null })),
    isMultiSelect: true,
    writable: true,
  });
// `?rows=` grows the table past what the virtualizer mounts.
const ROW_COUNT = Number(params.get('rows') ?? 30);
const ROWS: DatabaseRow[] = Array.from({ length: ROW_COUNT }, (_, index) => ({
  rowId: `row-${index}`,
  cells: {
    title:
      SHIFT_OPEN_TITLE || ORDINARY_MENTION
        ? `entity-${index}`
        : `Task ${index + 1}`,
    owner: index % 2 ? 'Sam' : 'Alex',
    // One row wraps onto several lines.
    notes:
      index === LONG_ROW
        ? 'A long note that wraps onto several lines in a narrow column, so its row is taller than the others.'
        : `Note ${index + 1}`,
    tags: JSON.stringify(index === LONG_ROW ? TAG_LABELS : [TAG_LABELS[0]]),
  },
}));

// An editable compact table ends with the blank row that starts a record.
const BLANK_ROW_ID = 'blank';
const SHOWN_ROWS: DatabaseRow[] =
  COMPACT && CAN_EDIT ? [...ROWS, { rowId: BLANK_ROW_ID, cells: {} }] : ROWS;

const [remoteUsers, setRemoteUsers] = createSignal<DatabaseCellPresence[]>([]);
const [wraps, setWraps] = createSignal<Record<string, boolean>>(
  Object.fromEntries(COLUMNS.map((column) => [column.id, WRAP]))
);
Reflect.set(window, 'setRemoteUsers', setRemoteUsers);
const openedMentions: Array<{ id: string; shiftKey: boolean }> = [];
Reflect.set(window, 'openedMentions', openedMentions);

function Fixture() {
  return (
    <div
      class="bg-panel text-ink"
      classList={{ 'flex h-dvh flex-col': !COMPACT, 'h-dvh p-10': COMPACT }}
    >
      <Show when={COMPACT}>
        <p class="mb-4">The paragraph before the table.</p>
      </Show>
      <DatabaseTableView
        name="Tasks"
        preview={
          COMPACT
            ? {
                recordCount: ROWS.length,
                blankRowId: BLANK_ROW_ID,
                footer: <p class="mt-4">The paragraph after the table.</p>,
              }
            : undefined
        }
        rows={SHOWN_ROWS}
        isUnsavedRow={(rowId) => rowId === BLANK_ROW_ID}
        emptyState={
          COMPACT ? (
            <CompactTableMessage>No records yet.</CompactTableMessage>
          ) : undefined
        }
        addColumn={
          COMPACT && CAN_EDIT ? (
            <AddColumnButton iconOnly create={() => okAsync('new')} />
          ) : undefined
        }
        columns={COLUMNS}
        titleColumnId="title"
        sort={[]}
        widths={{ title: 180, owner: 140, notes: 220, tags: 160 }}
        canEdit={CAN_EDIT}
        pending={false}
        renderRowName={(row) => String(row().cells.title)}
        onOpen={() => {}}
        onSort={() => {}}
        remoteUsers={remoteUsers()}
        wraps={wraps()}
        onWrapColumn={(columnId, wrap) =>
          setWraps((current) => ({ ...current, [columnId]: wrap }))
        }
        renderCell={(row, column, options) => (
          <GridCell
            column={column()}
            value={row().cells[column().id] ?? null}
            canEdit={CAN_EDIT}
            renderMentionValue={
              SHIFT_OPEN_TITLE || ORDINARY_MENTION
                ? (id) => <span>{id}</span>
                : undefined
            }
            onOpenMention={
              column().id === 'title' && (SHIFT_OPEN_TITLE || ORDINARY_MENTION)
                ? (id, _entityType, event) => {
                    openedMentions.push({
                      id,
                      shiftKey: Boolean(event?.shiftKey),
                    });
                  }
                : undefined
            }
            shiftOpensMention={column().id === 'title' && SHIFT_OPEN_TITLE}
            // A document's table types into the rich text editor.
            renderTextEditor={
              COMPACT
                ? (editor) => (
                    <CellMentionEditor
                      {...editor}
                      convertPaste={(text) => text}
                      renderMenu={() => null}
                    />
                  )
                : undefined
            }
            onWrite={async () => true}
            onAddOption={async () => true}
            {...options}
          />
        )}
      />
    </div>
  );
}

const dark = new URLSearchParams(location.search).get('theme') === 'dark';
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
