import { NOOP_SPAN, type Span } from '@macro-inc/observability';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { Dropdown } from '@ui';
import { createSignal, type JSX, type ParentProps, Show } from 'solid-js';
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../../constants';
import { PropertiesProvider } from '../../context/PropertiesContext';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
} from '../../core/context';
import type { EntityProperty, PropertyApiValues } from '../../types';
import type { CreatedEntity } from '../selectors/types';
import { EntityEditor, EntitySheetEditor } from './EntityEditor';

const agentId = 'bot|00000000-0000-0000-0000-000000000123';
const otherAgentId = 'bot|00000000-0000-0000-0000-000000000456';
// The viewer's own and team agents; `undefined` while they load.
const ownAgents = vi.hoisted(() => ({
  list: [{ id: 'bot|00000000-0000-0000-0000-000000000456' }] as
    | { id: string }[]
    | undefined,
}));
// What the project question answers, and the saves it was asked about.
const projectQuestion = vi.hoisted(() => ({
  answer: true,
  asked: [] as { projectId: string; after: string[] }[],
}));
// Agent setups the menu opened.
const agentSetups = vi.hoisted(() => [] as unknown[]);
const userId = 'macro|alice@example.com';
const TEAM = ['macro|alice@example.com', 'macro|teammate@example.com'];
// `null` is an account without a team: `GET /team` answers 204.
const team = vi.hoisted(() => ({ members: [] as string[] | null }));
// Names of the people with a Macro account, by user ID.
const accounts = vi.hoisted(() => new Map<string, string>());
// User IDs whose account lookup fails.
const failedLookups = vi.hoisted(() => new Set<string>());
// People outside the team who can open each task or project, by item ID.
const outsideTeam = vi.hoisted(() => new Map<string, string[]>());
// A lookup of who can open an item that answers over time, by item ID: its ids
// (`undefined` until it answers) and whether they are current rather than an
// older answer a refetch is replacing.
const outsideTeamAnswers = vi.hoisted(
  () => new Map<string, () => { ids: string[] | undefined; current: boolean }>()
);
// The Share invites a picker opened, by task.
const invites = vi.hoisted(() => [] as { taskId: string; email: string }[]);
// What each invite calls to give the pill focus back as its Share closes.
const inviteFocusReturns = vi.hoisted(() => [] as (() => void)[]);
// What each invite calls once its Share has reached the address.
const inviteDeliveries = vi.hoisted(() => [] as (() => void)[]);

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
  useUserId: () => () => 'macro|alice@example.com',
}));
vi.mock('@core/user', () => ({
  emailToId: (email: string) => `macro|${email}`,
  getShownEmailFor: (id: string | undefined, email?: string) =>
    id?.startsWith('macro|') ? id.slice('macro|'.length) : email || undefined,
  useAugmentUserWithDmActivity: () => (user: unknown) => user,
  hasNoAccount: () => false,
  tryMacroId: (id: string) => (id.startsWith('macro|') ? id : undefined),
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
vi.mock('@queries/share/outside-team-people', () => ({
  useOutsideTeamPeople: (entity: () => { id: string } | undefined) => {
    const answer = () => {
      const item = entity();
      if (!item) return { ids: undefined, current: false };
      const answers = outsideTeamAnswers.get(item.id);
      return answers
        ? answers()
        : { ids: outsideTeam.get(item.id) ?? [], current: true };
    };
    return { ids: () => answer().ids, current: () => answer().current };
  },
}));
vi.mock('@queries/auth/macro-account', () => ({
  useMacroAccountQuery: (userId: () => string | undefined) => ({
    get isPending() {
      return userId() === undefined;
    },
    get isError() {
      const id = userId();
      return id !== undefined && failedLookups.has(id);
    },
    isRefetchError: false,
    get data() {
      const id = userId();
      if (id === undefined || failedLookups.has(id)) return undefined;
      const name = accounts.get(id);
      return name === undefined ? null : { id, name };
    },
  }),
}));
vi.mock('./task-share-invite', () => ({
  TaskShareInvite: (props: {
    taskId: string;
    email: string;
    onInvited: (span: Span) => void;
    returnFocus: () => void;
  }) => {
    invites.push({ taskId: props.taskId, email: props.email });
    inviteFocusReturns.push(props.returnFocus);
    inviteDeliveries.push(() => props.onInvited(NOOP_SPAN));
    return null;
  },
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
  useAssignableAgents: (enabled: () => boolean) => ({
    agents: () =>
      enabled()
        ? [
            {
              id: 'bot|00000000-0000-0000-0000-000000000123',
              name: 'Research assistant',
              email: '@research',
            },
            {
              id: 'bot|00000000-0000-0000-0000-000000000456',
              name: 'Bid assistant',
              email: '@bid',
            },
          ]
        : [],
    own: () => (enabled() ? ownAgents.list : undefined),
  }),
}));
// The question reads the project's tasks and opens a dialog; this stands in
// for a person answering it.
vi.mock('../../agent-assignee/project-agent-guard', () => ({
  useProjectAgentGuard:
    (options: { projectId: string }) =>
    async (
      _before: { entity_id: string }[],
      after: { entity_id: string }[]
    ) => {
      projectQuestion.asked.push({
        projectId: options.projectId,
        after: after.map((ref) => ref.entity_id),
      });
      return projectQuestion.answer;
    },
}));
vi.mock('@app/features/agents-view/primitives/open-page', () => ({
  openAgentsPage: (_layout: unknown, page: string, params: unknown) =>
    agentSetups.push({ page, params }),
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
  // An editor opened where no properties panel keeps its picks listed.
  {
    withPanel = true,
    section,
  }: { withPanel?: boolean; section?: 'agents' | 'agents-only' } = {}
) {
  const onSave = vi.fn(
    async (
      _property: unknown,
      _value: PropertyApiValues,
      _names?: ReadonlyMap<string, string>
    ) => undefined
  );
  const [currentValue, setCurrentValue] = createSignal(value);
  const [editorOpen, setEditorOpen] = createSignal(true);
  const changeEditorOpen = (open: boolean) => setEditorOpen(open);
  const restoreFocus = vi.fn();
  const context: PropertyRootContextValue = {
    property: currentValue,
    pickedEntityName: () => undefined,
    canEdit: () => true,
    editorOpen,
    openEditor: () => changeEditorOpen(true),
    editorSection: () => section,
    closeEditor: () => changeEditorOpen(false),
    restoreFocus,
    onSave,
  };
  const editor = () => (
    <PropertyRootContext.Provider value={context}>
      <Editor selfFilter={selfFilter} />
    </PropertyRootContext.Provider>
  );
  render(() =>
    withPanel ? (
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
        {editor()}
      </PropertiesProvider>
    ) : (
      editor()
    )
  );
  return Object.assign(onSave, {
    setProperty: setCurrentValue,
    setEditorOpen: changeEditorOpen,
    restoreFocus,
  });
}

beforeAll(() => {
  // A key press puts the list in keyboard mode, which scrolls its row into view.
  Element.prototype.scrollIntoView = vi.fn();
});

beforeEach(() => {
  team.members = TEAM;
  accounts.clear();
  failedLookups.clear();
  invites.length = 0;
  inviteFocusReturns.length = 0;
  inviteDeliveries.length = 0;
  outsideTeam.clear();
  outsideTeamAnswers.clear();
  localStorage.clear();
  ownAgents.list = [{ id: otherAgentId }];
  projectQuestion.answer = true;
  projectQuestion.asked.length = 0;
  agentSetups.length = 0;
});

afterEach(() => {
  cleanup();
});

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
        const input = screen.getByRole('combobox');
        fireEvent.input(input, { target: { value: 'research' } });
        await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
        await screen.findByText('Research assistant');
      }
      // Unsearched, Teammate sits between the viewer and the agent.
      for (let step = 0; step < (search ? 1 : 2); step++) {
        fireEvent.keyDown(screen.getByRole('combobox'), {
          key: 'ArrowDown',
        });
      }
      // Confirming an IME candidate must not select the highlighted assignee.
      for (const composition of [{ isComposing: true }, { keyCode: 229 }]) {
        expect(
          fireEvent.keyDown(screen.getByRole('combobox'), {
            key: 'Enter',
            ...composition,
          })
        ).toBe(true);
        expect(screen.getByRole('combobox')).toHaveProperty(
          'value',
          search ? 'research' : ''
        );
      }
      fireEvent.keyDown(screen.getByRole('combobox'), {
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
      expect(screen.getByText('Agents')).toBeTruthy();
      fireEvent.input(screen.getByRole('combobox'), {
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
    expect(screen.queryByText('Agents')).toBeNull();
  });
});

/** The assignee ids the first save wrote. */
function savedIds(onSave: ReturnType<typeof setup>) {
  const value = onSave.mock.calls[0]?.[1];
  return value?.valueType === 'ENTITY'
    ? value.refs?.map((ref) => ref.entity_id)
    : undefined;
}

describe('the Agents section', () => {
  const withAgent = (...agents: string[]): EntityProperty => ({
    ...property,
    value: [
      { entity_id: userId, entity_type: 'USER' },
      ...agents.map((id) => ({ entity_id: id, entity_type: 'USER' as const })),
    ],
  });
  const task = { entityType: 'TASK' as const, blockId: 'task-id' };
  const project = { entityType: 'INITIATIVE' as const, blockId: 'project-id' };

  it('says what assigning an agent does, and what each agent would do', () => {
    setup(task, withAgent(agentId));
    expect(
      screen.getByText(
        'Agents start working as soon as you assign them, using your AI allowance.'
      )
    ).toBeTruthy();
    expect(screen.getByText('Works automatically')).toBeTruthy();
    expect(screen.getByText('Replaces Research assistant')).toBeTruthy();
  });

  it('replaces the assigned agent in one write that keeps the people', async () => {
    const assigned = withAgent(agentId);
    const onSave = setup(task, assigned);
    fireEvent.click(screen.getByText('Bid assistant'));
    expect(screen.getByText('Replaces Bid assistant')).toBeTruthy();
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(onSave.mock.calls[0]?.[1]).toEqual({
      valueType: 'ENTITY',
      refs: [
        { entity_id: userId, entity_type: 'USER' },
        { entity_id: otherAgentId, entity_type: 'USER' },
      ],
    });
  });

  it('keeps a legacy pair of agents until another agent is picked', async () => {
    const legacy = withAgent(agentId, otherAgentId);
    const people = setup(task, legacy);
    fireEvent.click(screen.getByText('Teammate'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(people).toHaveBeenCalledOnce());
    expect(savedIds(people)).toEqual([
      userId,
      agentId,
      otherAgentId,
      'macro|teammate@example.com',
    ]);
    cleanup();

    const onSave = setup(task, legacy);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(savedIds(onSave)).toEqual([userId, agentId]);
  });

  it('starts at the first agent when opened from the agent pill', async () => {
    const onSave = setup(task, property, EntityEditor, { section: 'agents' });
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(savedIds(onSave)).toEqual([userId, agentId]);
  });

  it('lists agents alone when opened from Assign to agent', async () => {
    const onSave = setup(task, property, EntityEditor, {
      section: 'agents-only',
    });
    expect(screen.queryByText('People')).toBeNull();
    expect(screen.queryByText('Alice')).toBeNull();
    expect(screen.getByText('Research assistant')).toBeTruthy();
    // A search finds agents, never people.
    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'alice' },
    });
    await waitFor(() =>
      expect(screen.getByText('No agents found')).toBeTruthy()
    );
    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'bid' },
    });
    await waitFor(() =>
      expect(screen.queryByText('Research assistant')).toBeNull()
    );
    fireEvent.click(screen.getByText('Bid assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    // The people already assigned stay.
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(savedIds(onSave)).toEqual([userId, otherAgentId]);
  });

  it('offers to create an agent only to someone with none of their own', () => {
    setup(task);
    expect(screen.queryByText('Create an agent')).toBeNull();
    cleanup();

    ownAgents.list = [];
    setup(task);
    fireEvent.click(screen.getByText('Create an agent'));
    expect(agentSetups).toEqual([
      { page: 'agents', params: { createAgentKind: 'agent' } },
    ]);
  });

  it('asks before a project gets a new agent, and saves nothing when declined', async () => {
    projectQuestion.answer = false;
    const declined = setup(project);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() =>
      expect(projectQuestion.asked).toEqual([
        { projectId: 'project-id', after: [userId, agentId] },
      ])
    );
    expect(declined).not.toHaveBeenCalled();
    cleanup();

    projectQuestion.answer = true;
    const accepted = setup(project);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(accepted).toHaveBeenCalledOnce());
  });

  it('never asks about a task', async () => {
    const onSave = setup(task);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
    expect(projectQuestion.asked).toEqual([]);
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
      fireEvent.input(screen.getByRole('combobox'), {
        target: { value: 'tea' },
      });
      await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
      expect(screen.getByText('Teammate')).toBeTruthy();
      expect(screen.queryByText('Research assistant')).toBeNull();
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'keeps agents past a full page of team members, in their own section',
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

      // Every person's address holds "res"; the agent still has its section.
      fireEvent.input(screen.getByRole('combobox'), {
        target: { value: 'res' },
      });
      await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
      expect(
        screen.getByText('Research assistant').closest('[data-agent-section]')
      ).not.toBeNull();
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

      const input = screen.getByRole('combobox');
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

      const input = screen.getByRole('combobox');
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

    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'outside' },
    });
    await screen.findByText('No users found');
    expect(screen.queryByText('Outside')).toBeNull();
  });

  it.each([EntityEditor, EntitySheetEditor])(
    'does not assign a non-team contact through search or Enter',
    async (Editor) => {
      const onSave = setup(undefined, property, Editor);
      const input = screen.getByRole('combobox');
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

  it('keeps custom people fields broad', () => {
    setup(undefined, { ...property, propertyDefinitionId: 'custom-people' });
    expect(screen.getByText('Outside')).toBeTruthy();
  });
});
describe('assigning by a whole address', () => {
  const freelancerId = 'macro|freelancer@example.com';
  const dismiss = (Editor: typeof EntityEditor) =>
    fireEvent.click(
      screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
    );

  it.each([EntityEditor, EntitySheetEditor])(
    'assigns someone outside the team by their whole address',
    async (Editor) => {
      accounts.set(freelancerId, 'Free Lancer');
      const onSave = setup(undefined, property, Editor);
      fireEvent.input(screen.getByRole('combobox'), {
        target: { value: ' Freelancer@Example.com ' },
      });
      const option = await screen.findByText('Free Lancer');
      expect(screen.queryByText('Teammate')).toBeNull();
      fireEvent.click(option);
      dismiss(Editor);
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledExactlyOnceWith(
          property,
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: userId, entity_type: 'USER' },
              { entity_id: freelancerId, entity_type: 'USER' },
            ],
          },
          new Map([[freelancerId, 'Free Lancer']])
        )
      );
    }
  );

  it('assigns someone outside the team from the keyboard', async () => {
    accounts.set(freelancerId, 'Free Lancer');
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' });
    const input = screen.getByRole('combobox');
    fireEvent.input(input, { target: { value: 'freelancer@example.com' } });
    await screen.findByText('Free Lancer');
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledWith(
        property,
        {
          valueType: 'ENTITY',
          refs: [
            { entity_id: userId, entity_type: 'USER' },
            { entity_id: freelancerId, entity_type: 'USER' },
          ],
        },
        new Map([[freelancerId, 'Free Lancer']])
      )
    );
  });

  it('finds no outsider by part of their address or their name', async () => {
    accounts.set(freelancerId, 'Free Lancer');
    setup();
    const input = screen.getByRole('combobox');
    for (const text of ['freelancer@example', 'freelancer', 'Free Lancer']) {
      fireEvent.input(input, { target: { value: text } });
      await screen.findByText('No users found');
      expect(screen.queryByText('Free Lancer')).toBeNull();
    }
  });

  it('lists a teammate typed by address alone', async () => {
    setup();
    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'teammate@example.com' },
    });
    await waitFor(() => expect(screen.queryByText('Alice')).toBeNull());
    expect(screen.getByText('Teammate')).toBeTruthy();
    expect(screen.queryByText('Research assistant')).toBeNull();
  });

  it.each([EntityEditor, EntitySheetEditor])(
    'invites an address without an account to an existing task and assigns it once Share reaches them',
    async (Editor) => {
      const onSave = setup(
        { entityType: 'TASK', blockId: 'task-id' },
        property,
        Editor
      );
      fireEvent.input(screen.getByRole('combobox'), {
        target: { value: 'new@example.com' },
      });
      fireEvent.click(await screen.findByText('Invite new@example.com'));
      await waitFor(() =>
        expect(invites).toEqual([
          { taskId: 'task-id', email: 'new@example.com' },
        ])
      );
      expect(onSave).not.toHaveBeenCalled();

      // Closing its Share gives the property's pill focus back.
      inviteFocusReturns[0]?.();
      expect(onSave.restoreFocus).toHaveBeenCalledOnce();

      inviteDeliveries[0]?.();
      await waitFor(() => expect(onSave).toHaveBeenCalledOnce());
      expect(savedIds(onSave)).toEqual([userId, 'macro|new@example.com']);
    }
  );

  it('assigns an invited address once, under its lowercase id', async () => {
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' });
    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'New@Example.com' },
    });
    fireEvent.click(await screen.findByText('Invite new@example.com'));
    await waitFor(() => expect(inviteDeliveries).toHaveLength(1));
    onSave.setProperty({
      ...property,
      value: [
        { entity_id: userId, entity_type: 'USER' },
        { entity_id: 'macro|New@Example.com', entity_type: 'USER' },
      ],
    });
    inviteDeliveries[0]?.();
    await Promise.resolve();
    expect(onSave).not.toHaveBeenCalled();
  });

  it('invites from a sheet without applying the picks made before', async () => {
    const onSave = setup(
      { entityType: 'TASK', blockId: 'task-id' },
      property,
      EntitySheetEditor
    );
    fireEvent.click(screen.getByText('Teammate'));
    fireEvent.input(screen.getByRole('combobox'), {
      target: { value: 'new@example.com' },
    });
    fireEvent.click(await screen.findByText('Invite new@example.com'));
    await waitFor(() =>
      expect(invites).toEqual([{ taskId: 'task-id', email: 'new@example.com' }])
    );
    expect(onSave).not.toHaveBeenCalled();
  });

  it('drops a found person once the address names someone else', async () => {
    accounts.set(freelancerId, 'Free Lancer');
    setup();
    const input = screen.getByRole('combobox');
    fireEvent.input(input, { target: { value: 'freelancer@example.com' } });
    await screen.findByText('Free Lancer');
    fireEvent.input(input, { target: { value: 'new@example.com' } });
    await screen.findByText(/new@example\.com isn’t on Macro yet/);
    expect(screen.queryByText('Free Lancer')).toBeNull();
  });

  it('says when an address could not be looked up, offering nothing to pick', async () => {
    failedLookups.add(freelancerId);
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' });
    const input = screen.getByRole('combobox');
    fireEvent.input(input, { target: { value: 'freelancer@example.com' } });
    await screen.findByText('Couldn’t look up freelancer@example.com.');
    expect(screen.queryByText(/Invite/)).toBeNull();
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.click(screen.getByText('Dismiss'));
    expect(onSave).not.toHaveBeenCalled();
  });

  it.each([
    { name: 'a new task', selfFilter: undefined },
    {
      name: 'a project',
      selfFilter: { entityType: 'INITIATIVE' as const, blockId: 'project-id' },
    },
  ])(
    'says an address has no account in $name, offering nothing to pick',
    async ({ selfFilter }) => {
      const onSave = setup(selfFilter);
      const input = screen.getByRole('combobox');
      fireEvent.input(input, { target: { value: 'new@example.com' } });
      await screen.findByText(/new@example\.com isn’t on Macro yet/);
      expect(screen.queryByText(/Invite/)).toBeNull();
      fireEvent.keyDown(input, { key: 'Enter' });
      fireEvent.click(screen.getByText('Dismiss'));
      expect(onSave).not.toHaveBeenCalled();
      expect(invites).toEqual([]);
    }
  );
});

describe('people outside your team', () => {
  const contractorId = 'macro|contractor@example.com';
  const contractor = 'contractor@example.com';
  const dismiss = (Editor: typeof EntityEditor) =>
    fireEvent.click(
      screen.getByText(Editor === EntitySheetEditor ? 'Done' : 'Dismiss')
    );
  const row = (name: string) =>
    Number(
      screen
        .getByText(name)
        .closest('[data-entity-index]')
        ?.getAttribute('data-entity-index')
    );
  const headedRow = () =>
    screen.getByText('Outside your team').nextElementSibling;

  it.each([EntityEditor, EntitySheetEditor])(
    'lists people who can open the task under their own heading, between the team and agents',
    async (Editor) => {
      outsideTeam.set('task-id', [contractorId]);
      setup(
        { entityType: 'TASK', blockId: 'task-id' },
        { ...property, value: null },
        Editor
      );
      expect(row('Teammate')).toBeLessThan(row(contractor));
      expect(row(contractor)).toBeLessThan(row('Research assistant'));
      expect(headedRow()?.textContent).toContain(contractor);

      fireEvent.input(screen.getByRole('combobox'), {
        target: { value: 'contr' },
      });
      await waitFor(() => expect(screen.queryByText('Teammate')).toBeNull());
      expect(screen.getByText(contractor)).toBeTruthy();
      expect(screen.queryByText('Outside your team')).toBeNull();
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'offers someone outside the team they assigned on the next task',
    async (Editor) => {
      outsideTeam.set('task-id', [contractorId]);
      const onSave = setup(
        { entityType: 'TASK', blockId: 'task-id' },
        property,
        Editor
      );
      fireEvent.click(screen.getByText(contractor));
      dismiss(Editor);
      await waitFor(() =>
        expect(onSave).toHaveBeenCalledWith(
          property,
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: userId, entity_type: 'USER' },
              { entity_id: contractorId, entity_type: 'USER' },
            ],
          },
          new Map([[contractorId, contractor]])
        )
      );

      cleanup();
      setup(
        { entityType: 'TASK', blockId: 'other-task-id' },
        { ...property, value: null },
        Editor
      );
      expect(headedRow()?.textContent).toContain(contractor);
    }
  );

  it.each([
    { Editor: EntityEditor, withPanel: true, where: 'popover' },
    { Editor: EntitySheetEditor, withPanel: true, where: 'sheet' },
    { Editor: EntityEditor, withPanel: false, where: 'editor without a panel' },
  ])(
    'lists someone just assigned by address under the heading, checked, to untick there, past a full page of teammates ($where)',
    async ({ Editor, withPanel }) => {
      const freelancerId = 'macro|freelancer@example.com';
      accounts.set(freelancerId, 'Free Lancer');
      team.members = [
        ...TEAM,
        ...Array.from(
          { length: 60 },
          (_, index) => `macro|person${index}@example.com`
        ),
      ];
      const onSave = setup(
        { entityType: 'TASK', blockId: 'task-id' },
        property,
        Editor,
        { withPanel }
      );
      const input = screen.getByRole('combobox');
      fireEvent.input(input, { target: { value: 'freelancer@example.com' } });
      await screen.findByText('Free Lancer');
      fireEvent.keyDown(input, { key: 'Enter' });

      await screen.findByText('Teammate');
      expect(headedRow()?.textContent).toContain('Free Lancer');
      const checkbox = () =>
        screen
          .getByText('Free Lancer')
          .closest('[data-entity-index]')
          ?.querySelector('input');
      expect(checkbox()).toHaveProperty('checked', true);

      fireEvent.click(screen.getByText('Free Lancer'));
      expect(checkbox()).toHaveProperty('checked', false);
      dismiss(Editor);
      expect(onSave).not.toHaveBeenCalled();
    }
  );

  it.each([EntityEditor, EntitySheetEditor])(
    'holds the list still while open once who can open the task is current, after showing an older answer until it is',
    async (Editor) => {
      const freelancerId = 'macro|freelancer@example.com';
      const freelancer = 'freelancer@example.com';
      const [access, setAccess] = createSignal<{
        ids: string[] | undefined;
        current: boolean;
      }>({ ids: undefined, current: false });
      outsideTeamAnswers.set('task-id', access);
      setup(
        { entityType: 'TASK', blockId: 'task-id' },
        { ...property, value: null },
        Editor
      );
      expect(screen.queryByText('Outside your team')).toBeNull();

      setAccess({ ids: [contractorId], current: false });
      expect(headedRow()?.textContent).toContain(contractor);

      setAccess({ ids: [freelancerId], current: true });
      expect(headedRow()?.textContent).toContain(freelancer);
      expect(screen.queryByText(contractor)).toBeNull();

      setAccess({ ids: [contractorId, freelancerId], current: true });
      expect(headedRow()?.textContent).toContain(freelancer);
      expect(screen.queryByText(contractor)).toBeNull();
    }
  );

  it('remembers no teammate or agent it assigned', async () => {
    const onSave = setup({ entityType: 'TASK', blockId: 'task-id' });
    fireEvent.click(screen.getByText('Teammate'));
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.click(screen.getByText('Dismiss'));
    await waitFor(() => expect(onSave).toHaveBeenCalled());

    cleanup();
    team.members = [userId];
    setup(
      { entityType: 'TASK', blockId: 'other-task-id' },
      { ...property, value: null }
    );
    expect(screen.queryByText('Outside your team')).toBeNull();
    expect(screen.queryByText('Teammate')).toBeNull();
  });

  it('lists people who can open a project, without a heading for a viewer with no team', () => {
    outsideTeam.set('project-id', [contractorId]);
    team.members = null;
    setup(
      { entityType: 'INITIATIVE', blockId: 'project-id' },
      { ...property, value: null }
    );
    expect(screen.getByText(contractor)).toBeTruthy();
    expect(screen.queryByText('Outside your team')).toBeNull();
  });

  it('asks about no one outside the team in a custom people field', () => {
    outsideTeam.set('task-id', [contractorId]);
    setup(
      { entityType: 'TASK', blockId: 'task-id' },
      {
        ...property,
        propertyDefinitionId: 'custom-people',
        displayName: 'Participants',
        value: null,
      }
    );
    expect(screen.queryByText('Outside your team')).toBeNull();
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
      fireEvent.input(screen.getByRole('combobox'), {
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
});

describe('people in a picker sheet', () => {
  it('drops the picks on Escape and saves them on Done', async () => {
    const dropped = setup(undefined, property, EntitySheetEditor);
    fireEvent.click(screen.getByText('Research assistant'));
    fireEvent.keyDown(screen.getByRole('combobox'), {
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
