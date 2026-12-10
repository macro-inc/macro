import type { ProjectsContext } from '@app/features/projects/context/projects-context';
import type { ProjectFilters } from '@app/features/projects/core/project';
import type { ProjectRowProps } from '@app/features/projects/project-row';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { CrmRecordScope } from './core/record';
import { CrmRecordProjects } from './record-projects-adapter';

const { openWithSplit, popoverSplit, linkedProjects, readFilters } = vi.hoisted(
  () => ({
    openWithSplit: vi.fn(),
    popoverSplit: vi.fn(),
    // Projects the server links to each record, keyed by record id.
    linkedProjects: {
      acme: [{ id: 'launch', name: 'Acme launch' }],
      ada: [{ id: 'onboarding', name: 'Ada onboarding' }],
    } as Record<string, { id: string; name: string }[]>,
    readFilters: vi.fn<(filters: ProjectFilters) => void>(),
  })
);

// The production entry's sources, answering only for a record's projects.
vi.mock('@app/features/projects/queries/project-sources', () => {
  const unused = (): never => {
    throw new Error('Unused capability');
  };
  return {
    createProjectSources: (): ProjectsContext => ({
      userId: () => 'viewer',
      createCollectionSource: (filters = () => ({})) => ({
        rows: () => {
          if (!mockRowsLoaded()) return undefined;
          const current = filters();
          readFilters(current);
          return (linkedProjects[current.crmRecord?.id ?? ''] ?? []).map(
            (project) => ({
              project: { ...project, updatedAt: '', access: 'edit' as const },
              properties: [],
            })
          );
        },
        loading: () => false,
        error: () => mockListError(),
        hasMore: () => false,
        loadingMore: () => false,
        loadMore: async () => {},
        refresh: async () => {},
      }),
      createProjectSource: unused,
      createProjectIdentitySource: unused,
      createPropertyDefinitionsSource: () => ({
        properties: () => [],
        loading: () => false,
        error: () => undefined,
      }),
      createCommands: () => ({
        createTask: vi.fn(),
        pending: () => false,
        create: vi.fn(),
        rename: vi.fn(),
        setMembers: vi.fn(),
        assignTasks: vi.fn(),
        delete: vi.fn(),
        deleteMany: vi.fn(),
        saveProperty: vi.fn(),
        saveProperties: vi.fn(),
      }),
    }),
  };
});
vi.mock('@app/features/project-templates/queries/templates', () => ({
  useProjectTemplates: () => ({ enabled: () => false }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false, loading: false }),
}));
vi.mock('@app/features/crm/crm-record-properties', () => ({
  useCrmRecordRows: () => ({
    defaults: () => [],
    hiddenDefinitionIds: () => [],
  }),
}));
vi.mock('@app/features/next-soup/actions', () => ({
  makeCopyLinkAction: () => ({ executeByBlock: vi.fn() }),
  makeCopyEntityIdAction: () => ({ executeById: vi.fn() }),
  makeFavoriteAction: () => ({
    isFavorited: () => false,
    execute: vi.fn(async () => {}),
  }),
}));
vi.mock('@app/features/entity-appearance/entity-appearance', () => ({
  useChangeEntityIcon: () => vi.fn(),
}));
vi.mock('@app/features/tasks-view/tasks-create-action', () => ({
  TasksCreateAction: () => null,
}));
vi.mock('@app/features/projects/views/projects-collection', () => ({}));
vi.mock('@app/features/projects/views/project-assignment', () => ({}));
vi.mock('@app/features/projects/project-share', () => ({}));
vi.mock('@app/features/projects/project-collection-persistence', () => ({}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit, popoverSplit }),
}));
vi.mock('@components/app/split-layout/layoutUtils', async (original) => ({
  ...(await original<
    typeof import('@components/app/split-layout/layoutUtils')
  >()),
  useSplitPanelOrThrow: () => ({
    splitHotkeyScope: 'customers',
    isPanelActive: () => true,
  }),
}));
// No split shows the project yet, so opening one goes through the layout.
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => undefined,
}));
// The list engine and row cells have their own coverage.
vi.mock('@app/components/list/ListViewport', () => ({
  ListViewport: <T,>(props: {
    items: readonly T[];
    children: (item: T) => JSX.Element;
  }) => <For each={props.items}>{(item) => props.children(item)}</For>,
}));
vi.mock('@app/components/list', () => ({
  useListInteractions: () => ({
    selection: { set: vi.fn(), toggle: vi.fn(), clear: vi.fn() },
  }),
}));
vi.mock(
  '@app/features/tasks-view/components/task-list/TaskGroupHeader',
  () => ({ TaskGroupHeader: () => null })
);
vi.mock('@app/features/projects/project-row', () => ({
  PROJECT_GRID_COLUMNS: [],
  PROJECT_TOUCH_GRID_COLUMNS: [],
  ProjectListHeader: () => null,
  ProjectRow: (props: ProjectRowProps) => (
    <div role="row" id={props.rowId} onClick={(event) => props.onOpen(event)}>
      {props.row.project.name}
    </div>
  ),
}));

// What the record's projects read answers; read lazily by the sources above.
const [mockRowsLoaded, setMockRowsLoaded] = createSignal(true);
const [mockListError, setMockListError] = createSignal<Error>();

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  setMockRowsLoaded(true);
  setMockListError(undefined);
});

const company: CrmRecordScope = {
  type: 'company',
  id: 'acme',
  domains: ['acme.example'],
};
const contact: CrmRecordScope = {
  type: 'contact',
  id: 'ada',
  emails: ['ada@acme.example'],
  companyId: 'acme',
};

it.each([
  { scope: company, name: 'Acme launch', projectId: 'launch' },
  { scope: contact, name: 'Ada onboarding', projectId: 'onboarding' },
])(
  'lists the projects linked to a $scope.type and opens one',
  async ({ scope, name, projectId }) => {
    render(() => <CrmRecordProjects scope={scope} />);
    fireEvent.click(await screen.findByText(name));
    expect(readFilters).toHaveBeenLastCalledWith(
      expect.objectContaining({
        crmRecord: { type: scope.type, id: scope.id },
      })
    );
    expect(openWithSplit).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ type: 'initiative', id: projectId }),
      { preferNewSplit: false }
    );
  }
);

it('opens a project in a new split on Shift-click', async () => {
  render(() => <CrmRecordProjects scope={company} />);
  fireEvent.click(await screen.findByText('Acme launch'), { shiftKey: true });
  expect(openWithSplit).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ type: 'initiative', id: 'launch' }),
    { preferNewSplit: true }
  );
});

it.each([
  {
    scope: company,
    linked: [{ id: SYSTEM_PROPERTY_IDS.COMPANIES, ref: ['acme', 'COMPANY'] }],
  },
  {
    scope: contact,
    linked: [
      { id: SYSTEM_PROPERTY_IDS.COMPANIES, ref: ['acme', 'COMPANY'] },
      { id: SYSTEM_PROPERTY_IDS.CONTACTS, ref: ['ada', 'CONTACT'] },
    ],
  },
])(
  'starts a new project linked to the $scope.type',
  async ({ scope, linked }) => {
    render(() => <CrmRecordProjects scope={scope} />);
    await screen.findByRole('row');
    fireEvent.click(screen.getByRole('button', { name: 'New project' }));
    await waitFor(() => expect(popoverSplit).toHaveBeenCalledOnce());
    const [content] = popoverSplit.mock.calls[0];
    expect(content).toMatchObject({ type: 'component', id: 'project-compose' });
    expect(
      content.params.initialDraft.properties.map(
        (draft: {
          property: { propertyDefinitionId: string };
          value: { refs: { entity_id: string; entity_type: string }[] };
        }) => ({
          id: draft.property.propertyDefinitionId,
          ref: draft.value.refs.map((ref) => [
            ref.entity_id,
            ref.entity_type,
          ])[0],
        })
      )
    ).toEqual(linked);
  }
);

it.each([
  { failure: 'its first read fails', loaded: false },
  { failure: 'a refresh fails over its loaded projects', loaded: true },
])('reports once that the list failed when $failure', async ({ loaded }) => {
  setMockRowsLoaded(loaded);
  const onFailure = vi.fn();
  render(() => <CrmRecordProjects scope={company} onFailure={onFailure} />);
  if (loaded) await screen.findByText('Acme launch');
  expect(onFailure).not.toHaveBeenCalled();

  setMockListError(new Error('CRM record not found'));
  await waitFor(() => expect(onFailure).toHaveBeenCalledOnce());
  setMockListError(new Error('CRM record not found'));
  expect(onFailure).toHaveBeenCalledOnce();
});
