import type { MentionsMenu } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu';
import type { EntityItem, UserItem } from '@core/context/quickAccess';
import type { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import { cleanup, render, screen } from '@solidjs/testing-library';
import {
  type ComponentProps,
  createResource,
  createSignal,
  Show,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DatabaseMentionPickerProps } from '../database/components/grid-cell';
import {
  databaseMentionFromItem,
  databaseMentionScope,
} from './core/native-mentions';
import {
  DatabaseMentionPicker,
  DatabaseMentionValue,
} from './database-mentions';

const nativeMenu = vi.hoisted(() =>
  vi.fn<(props: ComponentProps<typeof MentionsMenu>) => void>()
);
const projectSelector = vi.hoisted(() =>
  vi.fn<(props: ComponentProps<typeof PropertyEntitySelector>) => void>()
);
vi.mock('@property/editors/selectors/PropertyEntitySelector', () => ({
  PropertyEntitySelector: (
    props: ComponentProps<typeof PropertyEntitySelector>
  ) => {
    projectSelector(props);
    return <div data-testid="project-selector" />;
  },
}));
const displayHook = vi.hoisted(() => vi.fn());
const toast = vi.hoisted(() => ({ failure: vi.fn() }));
vi.mock('@core/component/Toast/Toast', () => ({ toast }));
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/entityUtils',
  () => ({ getBlockNameFromEntity: () => 'md' })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu',
  () => ({
    MentionsMenu: (props: ComponentProps<typeof MentionsMenu>) => {
      nativeMenu(props);
      return <div data-testid="native-mentions" />;
    },
  })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({
    StaticMarkdown: (props: { markdown: string }) => (
      <span>{props.markdown}</span>
    ),
  })
);
vi.mock('@property/hooks/usePropertyEntityDisplay', () => ({
  usePropertyEntityDisplay: displayHook,
}));
vi.mock('@core/component/UserIcon', () => ({
  UserIcon: (props: { suppressClick: boolean; showTooltip: boolean }) => (
    <span
      data-testid="person-icon"
      data-suppress-click={props.suppressClick}
      data-tooltip={props.showTooltip}
    />
  ),
}));
const ada: UserItem = {
  kind: 'user',
  bucket: 'person',
  id: 'search-index-ada',
  data: { id: 'macro|ada@example.com', name: 'Ada', email: 'ada@example.com' },
  searchText: 'Ada',
  sortTimestamp: 0,
  timestamps: {},
};
const task: EntityItem = {
  kind: 'entity',
  bucket: 'task',
  id: 'search-index-task',
  data: {
    type: 'document',
    id: 'task-id',
    name: 'Ship it',
    ownerId: 'owner',
    fileType: 'md',
    subType: { type: 'task' },
  },
  searchText: 'Ship it',
  sortTimestamp: 0,
  timestamps: {},
};
beforeEach(() => {
  vi.clearAllMocks();
  displayHook.mockReturnValue({
    name: () => 'Ada',
    icon: () => <span />,
    isLoading: () => false,
  });
});
afterEach(cleanup);

function setup(overrides: Partial<DatabaseMentionPickerProps> = {}) {
  const select = vi.fn();
  const close = vi.fn();
  const searchChange = vi.fn();
  render(() => {
    const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
    return (
      <>
        <button ref={setAnchor} type="button">
          Current cell
        </button>
        <Show when={anchor()}>
          {(element) => (
            <DatabaseMentionPicker
              anchor={element()}
              value={null}
              search="Ada"
              onSelect={select}
              onClose={close}
              onSearchChange={searchChange}
              {...overrides}
            />
          )}
        </Show>
      </>
    );
  });
  const menu = nativeMenu.mock.calls.at(-1)?.[0];
  if (!menu) throw new Error('Native mention menu was not rendered');
  return { select, close, searchChange, menu };
}

describe('a Projects cell', () => {
  beforeEach(() => vi.stubGlobal('scrollTo', vi.fn()));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  function renderProjectPicker(value: string | null) {
    const select = vi.fn();
    const close = vi.fn();
    render(() => {
      const [anchor, setAnchor] = createSignal<HTMLButtonElement>();
      return (
        <>
          <button ref={setAnchor} type="button">
            Current cell
          </button>
          <Show when={anchor()}>
            {(element) => (
              <DatabaseMentionPicker
                anchor={element()}
                specificEntityType="INITIATIVE"
                value={value}
                search="spr"
                onSelect={select}
                onClose={close}
              />
            )}
          </Show>
        </>
      );
    });
    const selector = projectSelector.mock.calls.at(-1)?.[0];
    if (!selector) throw new Error('The Project picker was not rendered');
    return { select, close, selector };
  }

  it("picks with the task Project field's picker, searching what was typed", () => {
    const { select, selector } = renderProjectPicker(null);

    expect(nativeMenu).not.toHaveBeenCalled();
    expect(selector.config).toMatchObject({
      specificEntityType: 'INITIATIVE',
      isMultiSelect: false,
      initialSearch: 'spr',
    });
    selector.setSelectedOptions(new Set(['project-spring']), [
      { id: 'project-spring', entity_type: 'INITIATIVE', name: 'Spring' },
    ]);
    expect(select).toHaveBeenCalledWith({
      id: 'project-spring',
      entityType: 'INITIATIVE',
      label: 'Spring',
    });
  });

  it('changes the project, and keeps it when the same one is picked again', () => {
    const { select, close, selector } = renderProjectPicker('project-spring');

    expect([...selector.selectedOptions()]).toEqual(['project-spring']);
    // Picking the checked project unchecks it; that is no reason to clear.
    selector.setSelectedOptions(new Set(), []);
    expect(select).not.toHaveBeenCalled();
    selector.onClose?.();
    expect(close).toHaveBeenCalled();

    selector.setSelectedOptions(new Set(['project-autumn']), [
      { id: 'project-autumn', entity_type: 'INITIATIVE', name: 'Autumn' },
    ]);
    expect(select).toHaveBeenCalledWith({
      id: 'project-autumn',
      entityType: 'INITIATIVE',
      label: 'Autumn',
    });
  });
});

describe('native database mention adapter', () => {
  it('restricts CRM contacts to the contact bucket', () => {
    expect(databaseMentionScope('CONTACT')).toEqual({
      sources: ['documents'],
      documentBuckets: ['crm_contact'],
    });
  });

  it('uses canonical data IDs for users and tasks, not search index IDs', () => {
    expect(databaseMentionFromItem(ada)).toEqual({
      id: 'macro|ada@example.com',
      entityType: 'USER',
      label: 'Ada',
    });
    expect(databaseMentionFromItem(task)).toEqual({
      id: 'task-id',
      entityType: 'TASK',
      label: 'Ship it',
    });
  });

  it('restricts People at the native source and excludes groups and unrelated open tabs', () => {
    const { menu, select } = setup({ specificEntityType: 'USER' });
    expect(menu.animate).toBe(false);
    expect(menu.sources).toEqual(['users']);
    expect(menu.includeGroups).toBe(false);
    expect(menu.showOpenTabs).toBe(false);
    expect(menu.anchor).toBe(
      screen.getByRole('button', { name: 'Current cell' })
    );
    menu.onPick?.(task);
    expect(select).not.toHaveBeenCalled();
    expect(toast.failure).toHaveBeenCalledExactlyOnceWith(
      'This column holds another kind of mention. Choose one it lists.'
    );
    menu.onPick?.(ada);
    expect(select).toHaveBeenCalledExactlyOnceWith({
      id: 'macro|ada@example.com',
      entityType: 'USER',
      label: 'Ada',
    });
  });

  it('restricts Tasks at the document query source, not merely after selecting an item', () => {
    const { menu, select } = setup({ specificEntityType: 'TASK' });
    expect(menu.sources).toEqual(['documents']);
    expect(menu.documentBuckets).toEqual(['task']);
    menu.onPick?.(ada);
    expect(select).not.toHaveBeenCalled();
    menu.onPick?.(task);
    expect(select).toHaveBeenCalledExactlyOnceWith({
      id: 'task-id',
      entityType: 'TASK',
      label: 'Ship it',
    });
    expect(databaseMentionScope('DOCUMENT')).toEqual({
      sources: ['documents'],
      documentBuckets: ['note', 'snippet', 'document'],
    });
    expect(databaseMentionScope('DATABASE_ROW')).toEqual({
      sources: ['databaseRows'],
    });
    expect(
      databaseMentionFromItem({
        kind: 'databaseRow',
        id: 'row-123',
        data: {
          id: 'row-123',
          databaseId: 'db-1',
          tableId: 'tbl-1',
          title: 'Launch item',
          tableName: 'Tasks',
          databaseName: 'Ops',
          updatedAt: '2026-12-09T18:00:00Z',
        },
      })
    ).toEqual({
      id: 'row-123',
      entityType: 'DATABASE_ROW',
      label: 'Launch item',
    });
    expect(databaseMentionScope('CALENDAR_EVENT').sources).toEqual([]);
  });

  it('delegates native search and dismissal back to the cell', () => {
    const { menu, searchChange, close } = setup();
    expect(menu.menu.searchTerm()).toBe('Ada');
    menu.menu.setSearchTerm('Ada Lovelace');
    expect(searchChange).toHaveBeenCalledExactlyOnceWith('Ada Lovelace');
    menu.menu.setIsOpen(false);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("leaves a cell on Tab with the person it chose, or keeps the cell's value", () => {
    const leave = vi.fn();
    const { menu, select } = setup({
      specificEntityType: 'USER',
      onLeave: leave,
    });
    menu.onTab?.(1, ada);
    expect(select).toHaveBeenCalledExactlyOnceWith(
      { id: 'macro|ada@example.com', entityType: 'USER', label: 'Ada' },
      1
    );
    menu.onTab?.(-1, undefined);
    expect(leave).toHaveBeenCalledExactlyOnceWith(-1);
    menu.onTab?.(1, task);
    expect(leave).toHaveBeenLastCalledWith(1);
    expect(select).toHaveBeenCalledTimes(1);
  });

  it('keeps Tab moving through the list where nothing takes it', () => {
    expect(setup().menu.onTab).toBeUndefined();
  });
});

describe('database mention display', () => {
  it('renders a noninteractive person label inside the existing cell button', () => {
    render(() => (
      <button type="button">
        <DatabaseMentionValue id="ada" entityType="USER" />
      </button>
    ));
    expect(screen.getByRole('button', { name: 'Ada' })).toBeTruthy();
    expect(screen.getAllByRole('button')).toHaveLength(1);
    expect(screen.queryByRole('link')).toBeNull();
    const icon = screen.getByTestId('person-icon');
    expect(icon.getAttribute('data-suppress-click')).toBe('true');
    expect(icon.getAttribute('data-tooltip')).toBe('false');
  });

  it('keeps the rest of the grid mounted while a mention name loads', async () => {
    let resolve: (name: string) => void = () => {};
    const name = new Promise<string>((done) => {
      resolve = done;
    });
    displayHook.mockImplementation(() => {
      const [result] = createResource(() => name);
      return { name: result, icon: () => <span />, isLoading: () => false };
    });
    render(() => (
      <div>
        <input aria-label="Unrelated cell" value="keep editing" />
        <DatabaseMentionValue id="plan" entityType="DOCUMENT" />
      </div>
    ));
    const editor = screen.getByRole('textbox', { name: 'Unrelated cell' });
    editor.focus();
    expect(
      screen.getByRole('status', { name: 'Loading mention' })
    ).toBeTruthy();
    resolve('Project plan');
    await screen.findByText('Project plan');
    expect(screen.getByRole('textbox', { name: 'Unrelated cell' })).toBe(
      editor
    );
    expect(document.activeElement).toBe(editor);
  });
});
