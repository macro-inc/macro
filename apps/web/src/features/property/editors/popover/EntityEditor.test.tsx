import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { Dropdown } from '@ui';
import { CombinedError, createClient, type Exchange } from '@urql/core';
import {
  createRoot,
  createSignal,
  type JSX,
  type ParentProps,
  Show,
} from 'solid-js';
import {
  afterAll,
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { filter, fromPromise, mergeMap, pipe } from 'wonka';
import { SYSTEM_PROPERTY_IDS } from '../../constants';
import { PropertiesProvider } from '../../context/PropertiesContext';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
} from '../../core/context';
import { createTaskDependencyEditAccess } from '../../queries/task-dependency-edit-access';
import type { EntityProperty } from '../../types';
import type { CreatedEntity } from '../selectors/types';
import { EntityEditor, EntitySheetEditor } from './EntityEditor';

const agentId = 'bot|00000000-0000-0000-0000-000000000123';
const userId = 'macro|alice@example.com';
const TEAM = ['macro|alice@example.com', 'macro|teammate@example.com'];
// `null` is an account without a team: `GET /team` answers 204.
const team = vi.hoisted(() => ({ members: [] as string[] | null }));
const taskAccess = vi.hoisted(() => ({
  tasks: [] as { id: string; name: string }[],
  taskItems: undefined as (() => { id: string; name: string }[]) | undefined,
  client: undefined as ReturnType<typeof createClient> | undefined,
  query: vi.fn(),
  account: (): string => 'macro|alice@example.com',
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => {
    if (!taskAccess.client) throw new Error('Missing picker test client');
    return taskAccess.client;
  },
}));

// jsdom has no layout, so the virtualized list would render no rows.
vi.mock('virtua/solid', async () => {
  const { For } = await import('solid-js');
  return {
    Virtualizer: (props: {
      data: readonly unknown[];
      children: (item: unknown, index: () => number) => JSX.Element;
    }) => <For each={props.data}>{props.children}</For>,
  };
});
vi.mock('@core/context/user', () => ({
  useEmail: () => () => 'alice@example.com',
  useUserId: () => taskAccess.account,
}));
vi.mock('@core/user', () => ({
  emailToId: (email: string) => `macro|${email}`,
  useAugmentUserWithDmActivity: () => (user: unknown) => user,
}));
vi.mock('@core/user/util', () => ({
  idToEmail: (id: string) => id.replace('macro|', ''),
  idToDisplayName: (id: string) => {
    if (id === 'macro|alice@example.com') return 'Alice';
    if (id === 'macro|teammate@example.com') return 'Teammate';
    return id.replace('macro|', '');
  },
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => <span /> }));
vi.mock('@queries/contacts/use-directory', () => ({
  usePinnedContactUsers: () => () => [],
}));
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    isLoading: () => false,
    useList: (options: { buckets: string[]; searchTerm?: () => string }) => ({
      isLoading: () => false,
      isLoadingMore: () => false,
      hasMore: () => false,
      error: () => undefined,
      windowKey: () => undefined,
      loadMore: async () => {},
      items: () =>
        (options.buckets.includes('initiative')
          ? [
              {
                kind: 'initiative',
                id: 'project-launch',
                data: {
                  type: 'initiative',
                  id: 'project-launch',
                  name: 'Launch',
                },
              },
            ]
          : options.buckets.includes('task')
            ? (taskAccess.taskItems?.() ?? taskAccess.tasks).map((task) => ({
                kind: 'document' as const,
                id: task.id,
                data: {
                  type: 'document',
                  id: task.id,
                  name: task.name,
                  subType: { type: 'task' },
                },
              }))
            : [
                {
                  kind: 'user',
                  id: 'macro|alice@example.com',
                  data: {
                    id: 'macro|alice@example.com',
                    name: 'Alice',
                    email: 'alice@example.com',
                  },
                },
                {
                  kind: 'user',
                  id: 'macro|outside@example.com',
                  data: {
                    id: 'macro|outside@example.com',
                    name: 'Outside',
                    email: 'outside@example.com',
                  },
                },
              ]
        ).filter((item) =>
          item.data.name
            .toLowerCase()
            .includes(options.searchTerm?.().toLowerCase() ?? '')
        ),
    }),
  }),
}));
vi.mock('@entity', () => ({
  Entity: {
    Icon: () => <span />,
    Title: (props: { entity: { name: string } }) => (
      <span>{props.entity.name}</span>
    ),
  },
  isTaskEntity: () => false,
  createEmailsInfiniteQuery: () => ({
    data: [],
    isLoading: false,
    isPending: false,
  }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@app/features/crm/crm-search', () => ({
  useCrmCompanySearchSource: () => ({
    companies: () => [],
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    error: () => undefined,
    retry: async () => {},
  }),
}));
vi.mock('@app/features/crm/record-adapter', () => ({
  useCrmContactMentionSource: () => ({
    entities: () => [],
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
  }),
}));
vi.mock('@queries/soup/search', () => ({
  useSearchSoupQuery: () => ({ status: 'pending', isFetching: false }),
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isPending: false,
    isError: false,
    data: team.members
      ? { members: team.members.map((user_id) => ({ user_id })) }
      : null,
  }),
}));
vi.mock('../../queries/agent-assignees', () => ({
  useAgentAssignees: (enabled: () => boolean) => () =>
    enabled()
      ? [
          {
            id: 'bot|00000000-0000-0000-0000-000000000123',
            name: 'Research assistant',
            email: '@research',
          },
        ]
      : [],
}));
vi.mock('../../utils', async () => ({
  ...(await import('../../utils/typeGuards')),
  useSearchInputFocus: () => undefined,
}));
vi.mock('../selectors/OptionCheckBox', () => ({
  OptionCheckBox: (props: { checked: boolean }) => (
    <input type="checkbox" checked={props.checked} readOnly />
  ),
}));
vi.mock('@components/app/mobile/PickerSheet', () => ({
  PickerSheet: {
    Root: (props: ParentProps<{ open: boolean }>) => (
      <Show when={props.open}>
        <div role="dialog">{props.children}</div>
      </Show>
    ),
    Header: (props: { onDone: () => void }) => (
      <button onClick={props.onDone}>Done</button>
    ),
    Body: (props: ParentProps) => <>{props.children}</>,
  },
}));
// Creation itself is the projects feature's; this stands in for a server
// that creates the typed project and a composer that creates another.
vi.mock('@app/features/projects/project-property-creation', () => ({
  useProjectPropertyCreation: (options: {
    onComposerCreated: (project: CreatedEntity) => void;
  }) => ({
    label: () => 'New project',
    namedLabel: (name: string) => `Create project “${name}”`,
    createNamed: async (name: string) => ({
      id: 'project-new',
      entity_type: 'INITIATIVE',
      name,
    }),
    openComposer: () =>
      options.onComposerCreated({
        id: 'project-composed',
        entity_type: 'INITIATIVE',
        name: 'Composed',
      }),
  }),
}));
vi.mock('./EditorPopover', () => ({
  EditorPopover: (props: ParentProps<{ onClose: () => void }>) => (
    <div role="dialog">
      {props.children}
      <button onClick={props.onClose}>Dismiss</button>
    </div>
  ),
}));

const property: EntityProperty = {
  propertyId: 'assignees-property',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  displayName: 'Assignees',
  isMultiSelect: true,
  specificEntityType: 'USER',
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  value: [{ entity_id: userId, entity_type: 'USER' }],
};

function setup(
  selfFilter?: { entityType: EntityType; blockId?: string },
  value = property,
  Editor = EntityEditor,
  initiallyOpen = true
) {
  const onSave = vi.fn(async () => undefined);
  const [currentValue, setCurrentValue] = createSignal(value);
  const [editorOpen, setEditorOpen] = createSignal(initiallyOpen);
  const changeEditorOpen = (open: boolean) => setEditorOpen(open);
  const context: PropertyRootContextValue = {
    property: currentValue,
    pickedEntityName: () => undefined,
    canEdit: () => true,
    editorOpen,
    openEditor: () => changeEditorOpen(true),
    closeEditor: () => changeEditorOpen(false),
    onSave,
  };
  render(() => (
    <PropertiesProvider
      entityType="TASK"
      canEdit
      properties={() => [currentValue()]}
      onRefresh={() => {}}
      onPropertyAdded={() => {}}
      onPropertyDeleted={() => {}}
      saveHandler={{
        saveProperty: async () => {},
        saveDate: async () => {},
      }}
    >
      <PropertyRootContext.Provider value={context}>
        <Editor selfFilter={selfFilter} />
      </PropertyRootContext.Provider>
    </PropertiesProvider>
  ));
  return Object.assign(onSave, {
    setProperty: setCurrentValue,
    setEditorOpen: changeEditorOpen,
  });
}

beforeAll(() => {
  // A key press puts the list in keyboard mode, which scrolls its row into view.
  Element.prototype.scrollIntoView = vi.fn();
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

beforeEach(() => {
  team.members = TEAM;
  taskAccess.tasks = [];
  taskAccess.taskItems = undefined;
  taskAccess.query.mockReset();
  taskAccess.account = () => 'macro|alice@example.com';
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) =>
        fromPromise(
          (async () => ({
            ...(await taskAccess
              .query(operation.query, operation.variables, operation.context)
              .toPromise()),
            operation,
            stale: false,
            hasNext: false,
          }))()
        )
      )
    );
  taskAccess.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
});

afterEach(() => {
  cleanup();
});
afterAll(() => vi.unstubAllGlobals());

describe('popover keyboard dismissal', () => {
  it('leaves composing Escape to the IME and closes on ordinary Escape', async () => {
    const { EditorPopover } =
      await vi.importActual<typeof import('./EditorPopover')>(
        './EditorPopover'
      );
    const onClose = vi.fn();
    render(() => (
      <Dropdown defaultOpen>
        <EditorPopover onClose={onClose}>
          <input aria-label="Picker search" />
        </EditorPopover>
      </Dropdown>
    ));
    const input = screen.getByRole('textbox');
    for (const composition of [{ isComposing: true }, { keyCode: 229 }]) {
      const event = new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
        ...composition,
      });
      input.dispatchEvent(event);
      expect(onClose).not.toHaveBeenCalled();
      expect(event.defaultPrevented).toBe(false);
    }
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();
  });
});

describe('assigning an agent through task and project properties', () => {
  it.each([
    { Editor: EntityEditor, search: false },
    { Editor: EntitySheetEditor, search: false },
    { Editor: EntityEditor, search: true },
    { Editor: EntitySheetEditor, search: true },
  ])(
    'supports keyboard agent assignment (search: $search)',
    async ({ Editor, search }) => {
      const onSave = setup(undefined, property, Editor);
      if (search) {
        const input = screen.getByRole('textbox');
        fireEvent.input(input, { target: { value: 'research' } });
        await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
        await screen.findByText('Research assistant');
      }
      // Unsearched, Teammate sits between the viewer and the agent.
      for (let step = 0; step < (search ? 1 : 2); step++) {
        fireEvent.keyDown(screen.getByRole('textbox'), {
          key: 'ArrowDown',
        });
      }
      // Confirming an IME candidate must not select the highlighted assignee.
      for (const composition of [{ isComposing: true }, { keyCode: 229 }]) {
        expect(
          fireEvent.keyDown(screen.getByRole('textbox'), {
            key: 'Enter',
            ...composition,
          })
        ).toBe(true);
        expect(screen.getByRole('textbox')).toHaveProperty(
          'value',
          search ? 'research' : ''
        );
      }
      fireEvent.keyDown(screen.getByRole('textbox'), {
        key: 'Enter',
      });
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledExactlyOnceWith(
          property,
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: userId, entity_type: 'USER' },
              { entity_id: agentId, entity_type: 'USER' },
            ],
          },
          new Map([[agentId, 'Research assistant']])
        )
      );
    }
  );
  it.each([
    { name: 'new task', selfFilter: undefined },
    {
      name: 'existing task',
      selfFilter: { entityType: 'TASK' as const, blockId: 'task-id' },
    },
    { name: 'new project', selfFilter: { entityType: 'INITIATIVE' as const } },
    {
      name: 'existing project',
      selfFilter: { entityType: 'INITIATIVE' as const, blockId: 'project-id' },
    },
  ])(
    'saves the bot principal alongside the human assignee in a $name',
    async ({ selfFilter }) => {
      const onSave = setup(selfFilter);
      expect(screen.getByText('Alice')).toBeTruthy();
      expect(screen.getByText('Agent')).toBeTruthy();
      expect(
        screen.queryByText(
          'Agents assigned to this project automatically take on tasks created in or moved into it. Use a shared team agent for tasks added by teammates.'
        ) !== null
      ).toBe(selfFilter?.entityType === 'INITIATIVE');
      fireEvent.input(screen.getByRole('textbox'), {
        target: { value: 'research' },
      });
      await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
      fireEvent.click(screen.getByText('Research assistant'));
      expect(onSave).not.toHaveBeenCalled();
      fireEvent.click(screen.getByText('Dismiss'));
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledExactlyOnceWith(
          property,
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: userId, entity_type: 'USER' },
              { entity_id: agentId, entity_type: 'USER' },
            ],
          },
          new Map([[agentId, 'Research assistant']])
        )
      );
    }
  );

  it.each(['TASK', 'INITIATIVE'] as const)(
    'does not resave an unchanged assignment and can remove the agent from %s',
    async (entityType) => {
      const assigned: EntityProperty = {
        ...property,
        value: [{ entity_id: agentId, entity_type: 'USER' }],
      };
      const unchanged = setup({ entityType, blockId: 'entity-id' }, assigned);
      fireEvent.click(screen.getByText('Dismiss'));
      expect(unchanged).not.toHaveBeenCalled();
      cleanup();
      const onSave = setup({ entityType, blockId: 'entity-id' }, assigned);
      fireEvent.click(screen.getByText('Research assistant'));
      fireEvent.click(screen.getByText('Dismiss'));
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledExactlyOnceWith(
          assigned,
          { valueType: 'ENTITY', refs: null },
          new Map([[agentId, 'Research assistant']])
        )
      );
    }
  );

  it('keeps agents out of unrelated people properties', () => {
    setup(
      { entityType: 'INITIATIVE', blockId: 'project-id' },
      {
        ...property,
        propertyDefinitionId: 'custom-people-property',
      }
    );
    expect(screen.getByText('Alice')).toBeTruthy();
    expect(screen.queryByText('Research assistant')).toBeNull();
    expect(
      screen.queryByText(
        'Agents assigned to this project automatically take on tasks created in or moved into it. Use a shared team agent for tasks added by teammates.'
      )
    ).toBeNull();
  });
});

describe('team-first assignees', () => {
  it.each([EntityEditor, EntitySheetEditor])(
    'lists you, then team members, then agents, and agents only on a real match',
    async (Editor) => {
      // The roster lists the viewer after a teammate; the picker still leads with them.
      team.members = ['macro|teammate@example.com', 'macro|alice@example.com'];
      setup(undefined, { ...property, value: null }, Editor);
      const row = (name: string) =>
        Number(
          screen
            .getByText(name)
            .closest('[data-entity-index]')
            ?.getAttribute('data-entity-index')
        );
      expect(row('Alice')).toBeLessThan(row('Teammate'));
      expect(row('Teammate')).toBeLessThan(row('Research assistant'));

      // "Research assistant | @research" holds t…e…a only as scattered letters.
      fireEvent.input(screen.getByRole('textbox'), {
        target: { value: 'tea' },
      });
      await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
      expect(screen.getByText('Teammate')).toBeTruthy();
      expect(screen.queryByText('Research assistant')).toBeNull();
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'keeps agents past a full page of team members, and ahead of people they match better',
    async (Editor) => {
      team.members = [
        ...TEAM,
        ...Array.from(
          { length: 60 },
          (_, index) => `macro|person${index}@resorts.example`
        ),
      ];
      setup(undefined, { ...property, value: null }, Editor);
      expect(screen.getByText('Research assistant')).toBeTruthy();

      // Every person's address holds "res"; only the agent's name starts with it.
      fireEvent.input(screen.getByRole('textbox'), {
        target: { value: 'res' },
      });
      await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
      expect(
        screen
          .getByText('Research assistant')
          .closest('[data-entity-index]')
          ?.getAttribute('data-entity-index')
      ).toBe('0');
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'keeps selected rows in place until the picker reopens',
    async (Editor) => {
      const onSave = setup(undefined, property, Editor);
      const teammateRow = screen
        .getByText('Teammate')
        .closest('[data-entity-index]')!;
      const originalIndex = teammateRow.getAttribute('data-entity-index');
      fireEvent.click(screen.getByText('Teammate'));
      const selectedRow = screen
        .getByText('Teammate')
        .closest('[data-entity-index]')!;
      expect(selectedRow.getAttribute('data-entity-index')).toBe(originalIndex);
      expect(selectedRow.querySelector('input')?.checked).toBe(true);
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      const selected: EntityProperty = {
        ...property,
        value: [
          { entity_id: userId, entity_type: 'USER' },
          { entity_id: 'macro|teammate@example.com', entity_type: 'USER' },
        ],
      };
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledWith(
          property,
          { valueType: 'ENTITY', refs: selected.value },
          new Map([['macro|teammate@example.com', 'Teammate']])
        )
      );
      cleanup();
      setup(undefined, selected, Editor);
      expect(
        Number(
          screen
            .getByText('Teammate')
            .closest('[data-entity-index]')!
            .getAttribute('data-entity-index')
        )
      ).toBeLessThan(
        Number(
          screen
            .getByText('Research assistant')
            .closest('[data-entity-index]')!
            .getAttribute('data-entity-index')
        )
      );
    }
  );
  it.each([EntityEditor, EntitySheetEditor])(
    'keeps a removed assignee searchable for re-adding in the same editor',
    async (Editor) => {
      const assigned: EntityProperty = {
        ...property,
        value: [
          { entity_id: 'macro|outside@example.com', entity_type: 'USER' },
        ],
      };
      const onSave = setup(undefined, assigned, Editor);
      fireEvent.click(screen.getByText('Outside'));

      const input = screen.getByRole('textbox');
      fireEvent.input(input, { target: { value: 'outside' } });
      const option = await screen.findByText('Outside');
      fireEvent.click(option);
      expect(
        option.closest('[data-entity-index]')?.querySelector('input')
      ).toHaveProperty('checked', true);

      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      expect(onSave).not.toHaveBeenCalled();
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'keeps a removed assignee searchable after closing and reopening',
    async (Editor) => {
      const assigned: EntityProperty = {
        ...property,
        value: [
          { entity_id: 'macro|outside@example.com', entity_type: 'USER' },
        ],
      };
      const onSave = setup(undefined, assigned, Editor);
      fireEvent.click(screen.getByText('Outside'));
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledWith(
          assigned,
          { valueType: 'ENTITY', refs: null },
          new Map([['macro|outside@example.com', 'Outside']])
        )
      );
      onSave.setProperty({
        ...assigned,
        propertyId: 'assignees-property-removed',
        value: [],
      });
      onSave.setEditorOpen(true);

      const input = screen.getByRole('textbox');
      fireEvent.input(input, { target: { value: 'outside' } });
      const option = await screen.findByText('Outside');
      fireEvent.click(option);
      expect(
        option.closest('[data-entity-index]')?.querySelector('input')
      ).toHaveProperty('checked', true);
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledWith(
          { ...assigned, propertyId: 'assignees-property-removed', value: [] },
          { valueType: 'ENTITY', refs: assigned.value },
          new Map([['macro|outside@example.com', 'Outside']])
        )
      );
    }
  );

  it('does not retain outsiders selected in custom people fields', async () => {
    const customPeople: EntityProperty = {
      ...property,
      propertyDefinitionId: 'custom-people',
      displayName: 'Participants',
      value: [{ entity_id: 'macro|outside@example.com', entity_type: 'USER' }],
    };
    const onSave = setup(undefined, customPeople);
    onSave.setEditorOpen(false);
    onSave.setProperty({ ...property, propertyId: 'saved-assignees' });
    onSave.setEditorOpen(true);

    fireEvent.input(screen.getByRole('textbox'), {
      target: { value: 'outside@example.com' },
    });
    await screen.findByText('No users found');
    expect(screen.queryByText('Outside')).toBeNull();
  });

  it.each([EntityEditor, EntitySheetEditor])(
    'does not assign a non-team contact through search or Enter',
    async (Editor) => {
      const onSave = setup(undefined, property, Editor);
      const input = screen.getByRole('textbox');
      expect(screen.getByText('Teammate')).toBeTruthy();
      expect(screen.queryByText('Outside')).toBeNull();
      fireEvent.input(input, { target: { value: 'outside' } });
      await waitFor(() => expect(screen.queryByText('Teammate')).toBeNull());
      expect(screen.queryByText('Outside')).toBeNull();
      fireEvent.keyDown(input, { key: 'Enter' });
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      expect(onSave).not.toHaveBeenCalled();
    }
  );

  it('removes a selected outsider missing from contacts', async () => {
    const assigned: EntityProperty = {
      ...property,
      value: [{ entity_id: 'macro|former@example.com', entity_type: 'USER' }],
    };
    const onSave = setup(undefined, assigned);
    fireEvent.click(screen.getByText('former@example.com'));
    expect(
      screen
        .getByText('former@example.com')
        .closest('[data-entity-index]')
        ?.querySelector('input')
    ).toHaveProperty('checked', false);
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledWith(
        assigned,
        { valueType: 'ENTITY', refs: null },
        new Map([['macro|former@example.com', 'former@example.com']])
      )
    );
  });

  it('keeps custom people fields broad and company owners strictly team-only', () => {
    setup(undefined, { ...property, propertyDefinitionId: 'custom-people' });
    expect(screen.getByText('Outside')).toBeTruthy();
    cleanup();
    setup(undefined, {
      ...property,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.COMPANY_OWNER,
    });
    expect(screen.getByText('Teammate')).toBeTruthy();
    expect(screen.queryByText('Outside')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Find contacts' })).toBeNull();
  });
});
describe('assigning yourself', () => {
  const unassigned: EntityProperty = { ...property, value: null };
  const editors = [
    { name: 'popover', Editor: EntityEditor, close: 'Dismiss' },
    { name: 'sheet', Editor: EntitySheetEditor, close: 'Done' },
  ];
  const owners = [
    { owner: 'new task', selfFilter: undefined },
    {
      owner: 'existing task',
      selfFilter: { entityType: 'TASK' as const, blockId: 'task-id' },
    },
    { owner: 'new project', selfFilter: { entityType: 'INITIATIVE' as const } },
    {
      owner: 'existing project',
      selfFilter: { entityType: 'INITIATIVE' as const, blockId: 'project-id' },
    },
  ];

  it.each(
    editors.flatMap((editor) =>
      owners.map((owner) => ({ ...editor, ...owner }))
    )
  )(
    'lists you without a team and saves you in a $owner ($name)',
    async ({ Editor, close, selfFilter }) => {
      team.members = null;
      const onSave = setup(selfFilter, unassigned, Editor);
      expect(screen.getAllByText('Alice')).toHaveLength(1);
      expect(screen.queryByRole('status')).toBeNull();

      fireEvent.click(screen.getByText('Alice'));
      fireEvent.click(screen.getByText(close));
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledExactlyOnceWith(
          unassigned,
          {
            valueType: 'ENTITY',
            refs: [{ entity_id: userId, entity_type: 'USER' }],
          },
          new Map([[userId, 'Alice']])
        )
      );
    }
  );

  it.each(editors)(
    'finds you by name without a team ($name)',
    async ({ Editor }) => {
      team.members = null;
      setup(undefined, unassigned, Editor);
      fireEvent.input(screen.getByRole('textbox'), {
        target: { value: 'ali' },
      });
      await waitFor(() =>
        expect(screen.queryByText('Research assistant')).toBeNull()
      );
      expect(screen.getAllByText('Alice')).toHaveLength(1);
    }
  );

  it.each(editors)(
    'lists you once, first, beside your team ($name)',
    ({ Editor }) => {
      team.members = ['macro|teammate@example.com', 'macro|alice@example.com'];
      setup(undefined, unassigned, Editor);
      const rows = [...document.querySelectorAll('[data-entity-index]')].map(
        (row) => row.textContent
      );
      expect(rows.filter((text) => text?.includes('Alice'))).toHaveLength(1);
      expect(rows[0]).toContain('Alice');
      expect(rows.filter((text) => text?.includes('Teammate'))).toHaveLength(1);
    }
  );

  it('keeps company owners strictly team-only without a team', () => {
    team.members = null;
    setup(undefined, {
      ...property,
      value: null,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.COMPANY_OWNER,
    });
    expect(screen.queryByText('Alice')).toBeNull();
  });
});

describe('people in a picker sheet', () => {
  it('drops the picks on Escape and saves them on Done', async () => {
    const dropped = setup(undefined, property, EntitySheetEditor);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.keyDown(screen.getByRole('textbox'), {
      key: 'Escape',
    });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(dropped).not.toHaveBeenCalled();
    cleanup();

    const onSave = setup(undefined, property, EntitySheetEditor);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Done'));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith(
        property,
        {
          valueType: 'ENTITY',
          refs: [
            { entity_id: userId, entity_type: 'USER' },
            { entity_id: agentId, entity_type: 'USER' },
          ],
        },
        new Map([[agentId, 'Research assistant']])
      )
    );
  });
});

describe('task dependency eligibility', () => {
  const blockedBy: EntityProperty = {
    ...property,
    propertyId: 'blocked-by',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.DEPENDS_ON,
    displayName: 'Blocked by',
    specificEntityType: 'TASK',
    value: [],
  };
  const blocking: EntityProperty = {
    ...blockedBy,
    propertyId: 'blocking',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.BLOCKING,
    displayName: 'Blocking',
    value: [{ entity_id: 'task-view', entity_type: 'TASK' }],
  };

  it.each([EntityEditor, EntitySheetEditor])(
    'lists viewable blockers but only editable dependents (%s)',
    async (Editor) => {
      taskAccess.tasks = [
        { id: 'task-edit', name: 'Editable' },
        { id: 'task-owner', name: 'Owned' },
        { id: 'task-view', name: 'View only' },
      ];
      let answer!: (value: unknown) => void;
      taskAccess.query.mockImplementation(() => ({
        toPromise: () =>
          new Promise((resolve) => {
            answer = resolve;
          }),
      }));
      setup({ entityType: 'TASK', blockId: 'task-self' }, blockedBy, Editor);
      expect(await screen.findByText('View only')).toBeTruthy();
      expect(taskAccess.query).not.toHaveBeenCalled();
      cleanup();

      const onSave = setup(
        { entityType: 'TASK', blockId: 'task-self' },
        blocking,
        Editor
      );
      await waitFor(() => expect(taskAccess.query).toHaveBeenCalledOnce());
      expect(screen.queryByText('Editable')).toBeNull();
      expect(screen.queryByText('View only')).toBeNull();
      answer({
        data: {
          user: {
            soup: {
              items: [
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'task-edit',
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'EDIT',
                  },
                },
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'task-owner',
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'OWNER',
                  },
                },
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'task-view',
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'VIEW',
                  },
                },
              ],
            },
          },
        },
      });
      fireEvent.click(await screen.findByText('Editable'));
      expect(screen.queryByText('View only')).toBeNull();
      fireEvent.click(
        screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
      );
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledWith(
          blocking,
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: 'task-view', entity_type: 'TASK' },
              { entity_id: 'task-edit', entity_type: 'TASK' },
            ],
          },
          new Map([['task-edit', 'Editable']])
        )
      );
    }
  );

  it('starts reading only when the Blocking picker opens', async () => {
    taskAccess.tasks = [{ id: 'task-edit', name: 'Editable' }];
    taskAccess.query.mockImplementation(() => ({
      toPromise: async () => ({ data: { user: { soup: { items: [] } } } }),
    }));
    const editor = setup(
      { entityType: 'TASK', blockId: 'task-self' },
      blocking,
      EntityEditor,
      false
    );
    expect(taskAccess.query).not.toHaveBeenCalled();
    editor.setEditorOpen(true);
    await waitFor(() => expect(taskAccess.query).toHaveBeenCalledOnce());
  });

  it('discards an old account answer and reads the new account', async () => {
    const [account, setAccount] = createSignal('account-one');
    taskAccess.account = account;
    taskAccess.tasks = [{ id: 'task-edit', name: 'Editable' }];
    const answers: ((value: unknown) => void)[] = [];
    taskAccess.query.mockImplementation(() => ({
      toPromise: () =>
        new Promise((resolve) => {
          answers.push(resolve);
        }),
    }));
    setup({ entityType: 'TASK', blockId: 'task-self' }, blocking);
    await waitFor(() => expect(taskAccess.query).toHaveBeenCalledOnce());
    await cacheSessionGeneration.transition(async () => {
      setAccount('account-two');
    });
    await waitFor(() => expect(taskAccess.query).toHaveBeenCalledTimes(2));
    answers[0]({
      data: {
        user: {
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupDocument',
                id: 'task-edit',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'EDIT',
                },
              },
            ],
          },
        },
      },
    });
    expect(screen.queryByText('Editable')).toBeNull();
    answers[1]({
      data: {
        user: {
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupDocument',
                id: 'task-edit',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'OWNER',
                },
              },
            ],
          },
        },
      },
    });
    expect(await screen.findByText('Editable')).toBeTruthy();
  });

  it('rejects the first account answer after an A to B to A switch', async () => {
    const [account, setAccount] = createSignal('account-one');
    taskAccess.account = account;
    const answers: ((value: unknown) => void)[] = [];
    taskAccess.query.mockImplementation(() => ({
      toPromise: () => new Promise((resolve) => answers.push(resolve)),
    }));
    const state = createRoot((dispose) => ({
      access: createTaskDependencyEditAccess(
        () => ['task-edit'],
        () => true
      ),
      dispose,
    }));
    try {
      await waitFor(() => expect(taskAccess.query).toHaveBeenCalledOnce());
      await cacheSessionGeneration.transition(async () => {
        setAccount('account-two');
      });
      await waitFor(() => expect(taskAccess.query).toHaveBeenCalledTimes(2));
      await cacheSessionGeneration.transition(async () => {
        setAccount('account-one');
      });
      await waitFor(() => expect(taskAccess.query).toHaveBeenCalledTimes(3));
      const allowed = {
        data: {
          user: {
            soup: {
              items: [
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'task-edit',
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'EDIT',
                  },
                },
              ],
            },
          },
        },
      };
      answers[0](allowed);
      await Promise.resolve();
      expect(state.access.isEligible('task-edit')).toBe(false);
      answers[1](allowed);
      await Promise.resolve();
      expect(state.access.isEligible('task-edit')).toBe(false);
      answers[2](allowed);
      await waitFor(() =>
        expect(state.access.isEligible('task-edit')).toBe(true)
      );
      expect(state.access.isEligible('task-edit')).toBe(true);
    } finally {
      state.dispose();
    }
  });

  it('uses the normal Retry action after an eligibility failure', async () => {
    taskAccess.tasks = [{ id: 'task-edit', name: 'Editable' }];
    taskAccess.query
      .mockReturnValueOnce({
        toPromise: async () => ({
          error: new CombinedError({ networkError: new Error('offline') }),
        }),
      })
      .mockReturnValue({
        toPromise: async () => ({
          data: {
            user: {
              soup: {
                items: [
                  {
                    __typename: 'GraphqlSoupDocument',
                    id: 'task-edit',
                    viewerPermission: {
                      __typename: 'GraphqlAccessLevelPermission',
                      accessLevel: 'EDIT',
                    },
                  },
                ],
              },
            },
          },
        }),
      });
    setup({ entityType: 'TASK', blockId: 'task-self' }, blocking);
    fireEvent.click(
      await screen.findByRole('button', { name: 'Retry options' })
    );
    expect(await screen.findByText('Editable')).toBeTruthy();
    expect(taskAccess.query).toHaveBeenCalledTimes(2);
  });

  it.each([500, 1000])(
    'reads one 50-task picker page from %i cached tasks',
    async (count) => {
      const tasks = Array.from(
        { length: count },
        (_, index) => `task-${index}`
      );
      const [ids, setIds] = createSignal(tasks);
      taskAccess.query.mockImplementation(() => {
        const offset = (taskAccess.query.mock.calls.length - 1) * 50;
        return {
          toPromise: async () => ({
            data: {
              user: {
                id: 'viewer',
                soup: {
                  items: tasks.slice(offset, offset + 50).map((id, index) => ({
                    __typename: 'GraphqlSoupDocument',
                    id,
                    viewerPermission: {
                      __typename: 'GraphqlAccessLevelPermission',
                      accessLevel: index === 0 ? 'VIEW' : 'EDIT',
                    },
                  })),
                },
              },
            },
          }),
        };
      });
      const state = createRoot((dispose) => ({
        access: createTaskDependencyEditAccess(ids, () => true),
        dispose,
      }));
      try {
        await waitFor(() =>
          expect(state.access.isEligible('task-49')).toBe(true)
        );
        expect(state.access.isEligible('task-0')).toBe(false);
        expect(state.access.isEligible('task-50')).toBe(false);
        expect(taskAccess.query).toHaveBeenCalledOnce();
        expect(taskAccess.query.mock.calls[0][1].input.initial.limit).toBe(50);
        setIds([...tasks]);
        expect(taskAccess.query).toHaveBeenCalledOnce();
        await state.access.loadMore();
        expect(taskAccess.query).toHaveBeenCalledTimes(2);
        expect(taskAccess.query.mock.calls[1][1].input.initial.limit).toBe(50);
        expect(state.access.isEligible('task-99')).toBe(true);
        expect(state.access.isEligible('task-49')).toBe(true);
        expect(state.access.isEligible('task-100')).toBe(false);
      } finally {
        state.dispose();
      }
    }
  );

  it.each([500, 1000])(
    'keeps picker reads and rendered rows bounded with %i cached tasks',
    async (count) => {
      const tasks = Array.from({ length: count }, (_, index) => ({
        id: `task-${index}`,
        name: `Task ${index}`,
      }));
      const [items, setItems] = createSignal(tasks);
      taskAccess.taskItems = items;
      taskAccess.query.mockReturnValue({
        toPromise: async () => ({
          data: {
            user: {
              id: 'viewer',
              soup: {
                items: tasks.slice(0, 50).map((task) => ({
                  __typename: 'GraphqlSoupDocument',
                  id: task.id,
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'EDIT',
                  },
                })),
              },
            },
          },
        }),
      });
      setup({ entityType: 'TASK', blockId: 'task-self' }, blocking);
      await screen.findByText('Task 49');
      expect(screen.getAllByText(/^Task \d+$/)).toHaveLength(50);
      expect(taskAccess.query).toHaveBeenCalledOnce();
      expect(taskAccess.query.mock.calls[0][1].input.initial.limit).toBe(50);
      setItems(
        items().map((task, index) =>
          index === count - 1 ? { ...task, name: 'Unrelated task' } : task
        )
      );
      await Promise.resolve();
      expect(taskAccess.query).toHaveBeenCalledOnce();
      expect(screen.getAllByText(/^Task \d+$/)).toHaveLength(50);
      setItems(
        items().map((task, index) =>
          index === 0 ? { ...task, name: 'Updated task' } : task
        )
      );
      expect(await screen.findByText('Updated task')).toBeTruthy();
      expect(taskAccess.query).toHaveBeenCalledOnce();
      expect(screen.queryByText('Unrelated task')).toBeNull();
    }
  );

  it('refreshes replaced later permission pages without rereading the first page', async () => {
    const tasks = Array.from({ length: 100 }, (_, index) => `task-${index}`);
    const replacement = Array.from(
      { length: 50 },
      (_, index) => `replacement-${index}`
    );
    const [ids, setIds] = createSignal(tasks);
    taskAccess.query.mockImplementation(() => {
      const call = taskAccess.query.mock.calls.length;
      let page = replacement;
      if (call === 1) page = tasks.slice(0, 50);
      if (call === 2) page = tasks.slice(50);
      if (call === 4) page = ['appended-task'];
      return {
        toPromise: async () => ({
          data: {
            user: {
              id: 'viewer',
              soup: {
                items: page.map((id) => ({
                  __typename: 'GraphqlSoupDocument',
                  id,
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'EDIT',
                  },
                })),
              },
            },
          },
        }),
      };
    });
    const state = createRoot((dispose) => ({
      access: createTaskDependencyEditAccess(ids, () => true),
      dispose,
    }));
    try {
      await waitFor(() =>
        expect(state.access.isEligible('task-49')).toBe(true)
      );
      await state.access.loadMore();
      expect(state.access.isEligible('task-99')).toBe(true);
      expect(state.access.hasMore()).toBe(false);
      setIds([...tasks.slice(0, 50), ...replacement]);
      expect(state.access.isEligible('task-99')).toBe(false);
      await waitFor(() =>
        expect(state.access.isEligible('replacement-49')).toBe(true)
      );
      expect(state.access.isEligible('task-99')).toBe(false);
      expect(state.access.isEligible('task-49')).toBe(true);
      expect(taskAccess.query).toHaveBeenCalledTimes(3);
      expect(taskAccess.query.mock.calls[2][1].input.initial.limit).toBe(50);
      expect(JSON.stringify(taskAccess.query.mock.calls[2][1])).not.toContain(
        'task-0'
      );
      setIds([...tasks.slice(0, 50), ...replacement, 'appended-task']);
      expect(state.access.isEligible('replacement-49')).toBe(true);
      expect(taskAccess.query).toHaveBeenCalledTimes(3);
      expect(state.access.hasMore()).toBe(true);
      await state.access.loadMore();
      expect(taskAccess.query).toHaveBeenCalledTimes(4);
      expect(taskAccess.query.mock.calls[3][1].input.initial.limit).toBe(1);
      expect(state.access.isEligible('appended-task')).toBe(true);
      expect(state.access.hasMore()).toBe(false);
      setIds([...tasks.slice(0, 50), ...replacement]);
      expect(state.access.isEligible('appended-task')).toBe(false);
      expect(taskAccess.query).toHaveBeenCalledTimes(4);
    } finally {
      state.dispose();
    }
  });

  it('reads the current page once and discards a previous generation', async () => {
    const { cacheSessionGeneration } = await import(
      '@graphql-cache/session-generation'
    );
    taskAccess.tasks = Array.from({ length: 40 }, (_, index) => ({
      id: `task-${index}`,
      name: `Task ${index}`,
    }));
    const answers: ((value: unknown) => void)[] = [];
    taskAccess.query.mockImplementation(() => ({
      toPromise: () =>
        new Promise((resolve) => {
          answers.push(resolve);
        }),
    }));
    setup({ entityType: 'TASK', blockId: 'task-self' }, blocking);
    await waitFor(() => expect(taskAccess.query).toHaveBeenCalledOnce());
    answers[0]({ data: { user: { soup: { items: [] } } } });
    expect(taskAccess.query).toHaveBeenCalledOnce();
    for (const [, variables] of taskAccess.query.mock.calls) {
      expect(variables.input.initial.limit).toBe(40);
      expect(variables.input.initial.limit).toBeGreaterThan(0);
    }
    await cacheSessionGeneration.transition(async () => {});
    for (const answer of answers)
      answer({
        data: {
          user: {
            soup: {
              items: [
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'task-0',
                  viewerPermission: {
                    __typename: 'GraphqlAccessLevelPermission',
                    accessLevel: 'EDIT',
                  },
                },
              ],
            },
          },
        },
      });
    expect(screen.queryByText('Task 0')).toBeNull();
  });
});

describe('the Project property', () => {
  const project: EntityProperty = {
    ...property,
    propertyId: 'project-property',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
    displayName: 'Project',
    isMultiSelect: false,
    specificEntityType: 'INITIATIVE',
    value: [{ entity_id: 'project-launch', entity_type: 'INITIATIVE' }],
  };

  it('saves a picked project with the name the picker showed', async () => {
    const unassigned: EntityProperty = { ...project, value: [] };
    const onSave = setup(
      { entityType: 'TASK', blockId: 'task-id' },
      unassigned
    );
    fireEvent.click(screen.getByText('Launch'));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith(
        unassigned,
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'project-launch', entity_type: 'INITIATIVE' }],
        },
        new Map([['project-launch', 'Launch']])
      )
    );
  });

  it('creates a typed project and saves it as the value', async () => {
    const unassigned: EntityProperty = { ...project, value: [] };
    const onSave = setup(
      { entityType: 'TASK', blockId: 'task-id' },
      unassigned
    );
    fireEvent.input(screen.getByPlaceholderText('Change project...'), {
      target: { value: 'Roadmap' },
    });
    fireEvent.click(await screen.findByText('Create project “Roadmap”'));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith(
        unassigned,
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'project-new', entity_type: 'INITIATIVE' }],
        },
        new Map([['project-new', 'Roadmap']])
      )
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('closes for New project and saves the project its composer created', async () => {
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' }, project);
    fireEvent.click(await screen.findByText('New project'));
    expect(screen.queryByRole('dialog')).toBeNull();
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith(
        project,
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'project-composed', entity_type: 'INITIATIVE' }],
        },
        new Map([['project-composed', 'Composed']])
      )
    );
  });

  it('offers no creation for other entity properties', async () => {
    setup({ entityType: 'TASK', blockId: 'task-id' });
    expect(await screen.findByText('Alice')).toBeTruthy();
    expect(screen.queryByText('New project')).toBeNull();
  });

  it('clears the project when the selected project is clicked again', async () => {
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' }, project);
    fireEvent.click(screen.getByText('Launch'));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith(
        project,
        { valueType: 'ENTITY', refs: null },
        new Map([['project-launch', 'Launch']])
      )
    );
  });
});
