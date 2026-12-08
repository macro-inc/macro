import type { EntityData } from '@entity';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../constants';
import type {
  Property,
  PropertyDefinitionDomain,
  PropertyOption,
} from '../types';
import { PropertyEditorDialog } from './PropertyEditorModal';
import type {
  PropertyEditorEntity,
  PropertyEditorState,
} from './state/propertyEditor';

type SavedProperties = { data?: Property[]; error?: Error };

const mocks = vi.hoisted(() => ({
  savedProperties: (): { data?: unknown[]; error?: Error } => ({ data: [] }),
  updateOptions: vi.fn(),
  tagSets: [] as unknown[],
  // People and agents the Assignees list offers past ada, bo and cy.
  agentOptions: [] as string[],
  // What a project's new-agent question answers, and the saves it was asked about.
  projectAnswer: true,
  projectQuestions: [] as { projectId: string; after: string[] }[],
}));

vi.mock('@queries/properties/entity', () => ({
  useEntityPropertiesQuery: () => ({
    get data() {
      return mocks.savedProperties().data;
    },
    get error() {
      return mocks.savedProperties().error;
    },
  }),
  useBulkUpdateEntityPropertyOptionsMutation: () => ({
    mutateAsync: mocks.updateOptions,
  }),
  useAddEntityPropertyMutation: () => ({}),
  useDeleteEntityPropertyMutation: () => ({}),
}));
vi.mock('@queries/properties/in-flight-options', () => ({
  useInFlightEntityPropertyOptions: () => () => undefined,
}));
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => ({ isLoading: false, data: mocks.tagSets }),
  useEnsureTagSetMutation: () => ({}),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => undefined,
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({ data: undefined }),
}));
vi.mock('@queries/team/members', () => ({
  useTeamMembers: () => ({
    users: () => [],
    isLoading: () => false,
    isError: () => false,
  }),
}));
vi.mock('@queries/share/outside-team-people', () => ({
  useOutsideTeamPeople: () => ({ ids: () => [], current: () => true }),
}));
vi.mock('@queries/contacts/use-directory', () => ({
  usePinnedContactUsers: () => () => [],
}));
vi.mock('../queries/agent-assignees', () => ({
  useAssignableAgents: () => ({ agents: () => [], own: () => undefined }),
}));
vi.mock('./hooks/useEntitiesForProperty', () => ({
  useEntitiesForProperty: (
    property: () => { specificEntityType?: string } | undefined,
    searchQuery: () => string
  ) => ({
    entities: () =>
      (property()?.specificEntityType === 'USER'
        ? [
            userOption('ada'),
            userOption('bo'),
            userOption('cy'),
            ...mocks.agentOptions.map(userOption),
          ]
        : [
            companyOption('acme'),
            companyOption('birch'),
            companyOption('cedar'),
          ]
      ).filter((entity) => entity.id.includes(searchQuery().trim())),
    typedAddress: () => undefined,
  }),
}));
vi.mock('../hooks/usePropertyEntityDisplay', () => ({
  usePropertyEntityDisplay: () => ({ icon: () => null }),
}));
// The question reads the project's tasks and opens a dialog; this stands in
// for a person answering it.
vi.mock('../agent-assignee/project-agent-guard', () => ({
  useProjectAgentGuard:
    (options: { projectId: string }) =>
    async (_before: unknown, after: { entity_id: string }[]) => {
      mocks.projectQuestions.push({
        projectId: options.projectId,
        after: after.map((ref) => ref.entity_id),
      });
      return mocks.projectAnswer;
    },
}));
vi.mock('@property/tags/TagEditorDialog', () => ({
  TagEditorDialog: () => null,
}));

function userOption(id: string) {
  return {
    kind: 'user',
    id,
    data: { id, email: `${id}@example.com`, name: id },
  };
}

function companyOption(id: string) {
  return {
    kind: 'entity',
    id,
    data: { type: 'crm_company', id, name: id, domains: [] },
  };
}

const TASK: PropertyEditorEntity = {
  id: 'task',
  name: 'Task',
  entityType: 'TASK',
};

function option(id: string): PropertyOption {
  return {
    id,
    property_definition_id: 'areas',
    display_order: 0,
    color: null,
    value: { type: 'string', value: id },
    created_at: '2026-01-01',
    updated_at: '2026-01-01',
  };
}

const AREAS: PropertyDefinitionDomain = {
  id: 'areas',
  displayName: 'Areas',
  valueType: 'SELECT_STRING',
  isMultiSelect: true,
  isMetadata: false,
  isSystem: false,
  owner: { scope: 'team', team_id: 'team' },
  options: [option('design'), option('docs'), option('release')],
  createdAt: new Date(0),
  updatedAt: new Date(0),
};

const ASSIGNEES: PropertyDefinitionDomain = {
  ...AREAS,
  id: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  displayName: 'Assignees',
  valueType: 'ENTITY',
  isSystem: true,
  specificEntityType: 'USER',
  options: undefined,
};

const CUSTOMERS: PropertyDefinitionDomain = {
  ...ASSIGNEES,
  id: 'customers',
  displayName: 'Customers',
  isSystem: false,
  specificEntityType: 'COMPANY',
};

const SAVED_AREAS: Property = {
  propertyId: 'areas-on-task',
  propertyDefinitionId: 'areas',
  displayName: 'Areas',
  isMultiSelect: true,
  owner: { scope: 'team', team_id: 'team' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'SELECT_STRING',
  value: ['design', 'docs'],
};

const SAVED_ASSIGNEES: Property = {
  propertyId: 'assignees-on-task',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  displayName: 'Assignees',
  isMultiSelect: true,
  specificEntityType: 'USER',
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  value: [
    { entity_id: 'ada', entity_type: 'USER' },
    { entity_id: 'bo', entity_type: 'USER' },
  ],
};

const SAVED_CUSTOMERS: Property = {
  ...SAVED_ASSIGNEES,
  propertyId: 'customers-on-task',
  propertyDefinitionId: 'customers',
  displayName: 'Customers',
  specificEntityType: 'COMPANY',
  value: [
    { entity_id: 'acme', entity_type: 'COMPANY' },
    { entity_id: 'birch', entity_type: 'COMPANY' },
  ],
};

function open(
  state: Partial<PropertyEditorState>,
  initiallyRead: SavedProperties = {}
) {
  const [savedProperties, setSavedProperties] = createSignal(initiallyRead);
  mocks.savedProperties = savedProperties;
  const onSave = vi.fn();
  render(() => (
    <PropertyEditorDialog
      isOpen
      state={{ mode: 'direct', selectedEntities: [TASK], ...state }}
      onModeChange={() => {}}
      onTargetChange={() => {}}
      onClose={() => {}}
      onSave={onSave}
    />
  ));
  const field = screen.getByRole<HTMLInputElement>('textbox');
  return { onSave, field, setSavedProperties };
}

beforeAll(() => {
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(() => {
  cleanup();
  mocks.savedProperties = () => ({ data: [] });
  mocks.updateOptions.mockReset();
  mocks.tagSets = [];
  mocks.agentOptions = [];
  mocks.projectAnswer = true;
  mocks.projectQuestions = [];
});

describe("a project's Assignees", () => {
  const BID = 'bot|bid';
  const RESEARCH = 'bot|research';
  const PROJECT: PropertyEditorEntity = {
    id: 'project',
    name: 'Project',
    entityType: 'INITIATIVE',
  };
  const withAgent: Property = {
    ...SAVED_ASSIGNEES,
    value: [
      { entity_id: 'ada', entity_type: 'USER' },
      { entity_id: BID, entity_type: 'USER' },
    ],
  };

  const replaced = {
    valueType: 'ENTITY',
    refs: [
      { entity_id: 'ada', entity_type: 'USER' },
      { entity_id: RESEARCH, entity_type: 'USER' },
    ],
  };
  it.each([
    { answer: false, saved: [] },
    { answer: true, saved: [replaced] },
  ])(
    'asks before a new agent replaces the one there (answered $answer)',
    async ({ answer, saved }) => {
      mocks.agentOptions = [BID, RESEARCH];
      mocks.projectAnswer = answer;
      const { onSave } = open(
        { selectedEntities: [PROJECT], targetProperty: ASSIGNEES },
        { data: [withAgent] }
      );
      fireEvent.click(screen.getByRole('option', { name: /research/ }));

      await waitFor(() =>
        expect(mocks.projectQuestions).toEqual([
          { projectId: 'project', after: ['ada', RESEARCH] },
        ])
      );
      await waitFor(() =>
        expect(onSave.mock.calls.map((call) => call[1])).toEqual(saved)
      );
    }
  );

  it("never asks about a task's Assignees", () => {
    mocks.agentOptions = [BID];
    const { onSave } = open(
      { targetProperty: ASSIGNEES },
      { data: [SAVED_ASSIGNEES] }
    );
    fireEvent.click(screen.getByRole('option', { name: /bid/ }));
    expect(onSave).toHaveBeenCalledOnce();
    expect(mocks.projectQuestions).toEqual([]);
  });
});

describe.each([
  {
    name: 'a multi-select property',
    definition: AREAS,
    saved: SAVED_AREAS,
    added: 'release',
    keeps: {
      valueType: 'SELECT_STRING',
      values: ['design', 'docs', 'release'],
    },
    removed: 'design',
    leaves: { valueType: 'SELECT_STRING', values: ['docs'] },
  },
  {
    name: 'a property holding several people',
    definition: ASSIGNEES,
    saved: SAVED_ASSIGNEES,
    added: 'cy',
    keeps: {
      valueType: 'ENTITY',
      refs: [
        { entity_id: 'ada', entity_type: 'USER' },
        { entity_id: 'bo', entity_type: 'USER' },
        { entity_id: 'cy', entity_type: 'USER' },
      ],
    },
    removed: 'ada',
    leaves: {
      valueType: 'ENTITY',
      refs: [{ entity_id: 'bo', entity_type: 'USER' }],
    },
  },
  {
    name: 'a property holding several companies',
    definition: CUSTOMERS,
    saved: SAVED_CUSTOMERS,
    added: 'cedar',
    keeps: {
      valueType: 'ENTITY',
      refs: [
        { entity_id: 'acme', entity_type: 'COMPANY' },
        { entity_id: 'birch', entity_type: 'COMPANY' },
        { entity_id: 'cedar', entity_type: 'COMPANY' },
      ],
    },
    removed: 'acme',
    leaves: {
      valueType: 'ENTITY',
      refs: [{ entity_id: 'birch', entity_type: 'COMPANY' }],
    },
  },
])('$name whose saved value has not been read', (scenario) => {
  it('saves nothing until the value arrives, then keeps it', () => {
    const { onSave, field, setSavedProperties } = open({
      targetProperty: scenario.definition,
    });

    fireEvent.keyDown(field, { key: 'Enter' });
    for (const row of screen.queryAllByRole('option')) fireEvent.click(row);
    expect(onSave).not.toHaveBeenCalled();

    setSavedProperties({ data: [scenario.saved] });
    fireEvent.keyDown(field, { key: 'Enter' });
    expect(onSave).not.toHaveBeenCalled();

    fireEvent.click(
      screen.getByRole('option', { name: new RegExp(scenario.added) })
    );

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual(scenario.keeps);
  });

  it('keeps the values when a search typed while loading matches nothing', () => {
    const { onSave, field, setSavedProperties } = open({
      targetProperty: scenario.definition,
    });

    fireEvent.input(field, { target: { value: 'nothing matches this' } });
    setSavedProperties({ data: [scenario.saved] });
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).not.toHaveBeenCalled();
  });

  it('adds the match of a search typed while loading on Enter', () => {
    const { onSave, field, setSavedProperties } = open({
      targetProperty: scenario.definition,
    });

    fireEvent.input(field, { target: { value: scenario.added } });
    setSavedProperties({ data: [scenario.saved] });
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual(scenario.keeps);
  });

  it('still removes one of the values once they are read', () => {
    const { onSave, setSavedProperties } = open({
      targetProperty: scenario.definition,
    });

    setSavedProperties({ data: [scenario.saved] });
    fireEvent.click(
      screen.getByRole('option', { name: new RegExp(scenario.removed) })
    );

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual(scenario.leaves);
  });

  it('saves nothing when reading the item fails', () => {
    const { onSave, field } = open(
      { targetProperty: scenario.definition },
      { data: [], error: new Error('refused') }
    );

    fireEvent.keyDown(field, { key: 'Enter' });
    for (const row of screen.queryAllByRole('option')) fireEvent.click(row);

    expect(onSave).not.toHaveBeenCalled();
  });
});

describe('a property that holds one value', () => {
  it('is replaced without waiting for the saved value', () => {
    const { onSave } = open({
      targetProperty: { ...AREAS, isMultiSelect: false },
    });

    fireEvent.click(screen.getByRole('option', { name: /release/ }));

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual({
      valueType: 'SELECT_STRING',
      values: ['release'],
    });
  });
});

describe('the tags of an item whose properties have not been read', () => {
  const TAGS = {
    id: 'tags',
    displayName: 'Tags',
    dataType: 'TAG',
    isMultiSelect: true,
    isMetadata: false,
    isSystem: false,
    scope: 'team',
    team_id: 'team',
  };
  const SAVED_TAGS: Property = {
    propertyId: 'tags-on-task',
    propertyDefinitionId: 'tags',
    displayName: 'Tags',
    isMultiSelect: true,
    owner: { scope: 'team', team_id: 'team' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    valueType: 'SELECT_STRING',
    value: ['launch', 'urgent'],
  };

  function openTags(initiallyRead: SavedProperties = {}) {
    mocks.tagSets = [
      {
        scope: 'team',
        definition: TAGS,
        options: ['launch', 'urgent', 'later'].map((id, index) => ({
          id,
          propertyDefinitionId: 'tags',
          displayOrder: index,
          value: { type: 'string', value: id },
        })),
      },
    ];
    return open({ mode: 'tag', targetProperty: undefined }, initiallyRead);
  }

  it('changes nothing until they arrive, then adds to them', () => {
    const { field, setSavedProperties } = openTags();

    fireEvent.keyDown(field, { key: 'Enter' });
    for (const row of screen.queryAllByRole('option')) fireEvent.click(row);
    expect(mocks.updateOptions).not.toHaveBeenCalled();

    setSavedProperties({ data: [SAVED_TAGS] });
    fireEvent.keyDown(field, { key: 'Enter' });
    expect(mocks.updateOptions).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('option', { name: /later/ }));

    expect(mocks.updateOptions).toHaveBeenCalledOnce();
    expect(mocks.updateOptions.mock.calls[0]![0].properties).toMatchObject([
      {
        currentOptionIds: ['launch', 'urgent'],
        nextOptionIds: ['launch', 'urgent', 'later'],
      },
    ]);
  });

  it('removes an applied tag once they are read', () => {
    const { setSavedProperties } = openTags();

    setSavedProperties({ data: [SAVED_TAGS] });
    fireEvent.click(screen.getByRole('option', { name: /launch/ }));

    expect(mocks.updateOptions).toHaveBeenCalledOnce();
    expect(mocks.updateOptions.mock.calls[0]![0].properties).toMatchObject([
      {
        currentOptionIds: ['launch', 'urgent'],
        nextOptionIds: ['urgent'],
      },
    ]);
  });

  it('adds to tags already read when a later read fails', () => {
    openTags({ data: [SAVED_TAGS], error: new Error('offline') });

    fireEvent.click(screen.getByRole('option', { name: /later/ }));

    expect(mocks.updateOptions).toHaveBeenCalledOnce();
    expect(mocks.updateOptions.mock.calls[0]![0].properties).toMatchObject([
      { nextOptionIds: ['launch', 'urgent', 'later'] },
    ]);
  });

  it('can still add a tag when nothing could be read', () => {
    openTags({ error: new Error('offline') });

    fireEvent.click(screen.getByRole('option', { name: /later/ }));

    expect(mocks.updateOptions).toHaveBeenCalledOnce();
    expect(mocks.updateOptions.mock.calls[0]![0].properties).toMatchObject([
      { currentOptionIds: [], nextOptionIds: ['later'] },
    ]);
  });
});

describe('Enter right after opening a picker', () => {
  const TAG_DEFINITION = {
    id: 'tags',
    display_name: 'Tags',
    data_type: 'TAG' as const,
    is_multi_select: true,
    is_metadata: false,
    is_system: false,
    owner: { scope: 'team' as const, team_id: 'team' },
    specific_entity_type: null,
    created_at: '2026-01-01',
    updated_at: '2026-01-01',
  };

  const AREAS_ON_TASK: Property = { ...SAVED_AREAS, options: AREAS.options };

  function taggedDocument(id: string, optionIds: string[]): EntityData {
    return {
      id,
      name: id,
      ownerId: 'macro|viewer@example.com',
      type: 'document',
      fileType: 'md',
      properties: [
        {
          id: `tags-on-${id}`,
          definition: TAG_DEFINITION,
          value: { type: 'SelectOption', value: optionIds },
        },
      ],
    };
  }

  it('leaves the values of a multi-select property alone', () => {
    const { onSave, field } = open(
      { targetProperty: AREAS_ON_TASK },
      { data: [AREAS_ON_TASK] }
    );

    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).not.toHaveBeenCalled();
  });

  it('leaves the people of a property holding several alone', () => {
    const { onSave, field } = open(
      { targetProperty: SAVED_ASSIGNEES },
      { data: [SAVED_ASSIGNEES] }
    );

    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).not.toHaveBeenCalled();
  });

  it('leaves the tags of several items alone', () => {
    mocks.tagSets = [
      {
        scope: 'team',
        definition: { ...TAG_DEFINITION, displayName: 'Tags' },
        options: ['launch', 'urgent', 'later'].map((id, index) => ({
          id,
          propertyDefinitionId: 'tags',
          displayOrder: index,
          value: { type: 'string', value: id },
        })),
      },
    ];
    const { field } = open({
      mode: 'tag',
      targetProperty: undefined,
      selectedEntities: [
        taggedDocument('first', ['launch']),
        taggedDocument('second', ['launch', 'urgent']),
      ],
    });

    fireEvent.keyDown(field, { key: 'Enter' });

    expect(mocks.updateOptions).not.toHaveBeenCalled();
  });

  it('clears the values once Clear all is chosen with the arrow keys', () => {
    const { onSave, field } = open(
      { targetProperty: AREAS_ON_TASK },
      { data: [AREAS_ON_TASK] }
    );

    fireEvent.keyDown(field, { key: 'ArrowDown' });
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual({
      valueType: 'SELECT_STRING',
      values: null,
    });
  });

  it('picks the row the arrow keys reach', () => {
    const { onSave, field } = open(
      { targetProperty: AREAS_ON_TASK },
      { data: [AREAS_ON_TASK] }
    );

    fireEvent.keyDown(field, { key: 'ArrowDown' });
    fireEvent.keyDown(field, { key: 'ArrowDown' });
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual({
      valueType: 'SELECT_STRING',
      values: ['docs'],
    });
  });

  it('adds what is typed on Enter', () => {
    const { onSave, field } = open(
      { targetProperty: AREAS_ON_TASK },
      { data: [AREAS_ON_TASK] }
    );

    fireEvent.input(field, { target: { value: 'release' } });
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).toHaveBeenCalledOnce();
    expect(onSave.mock.calls[0]![1]).toEqual({
      valueType: 'SELECT_STRING',
      values: ['design', 'docs', 'release'],
    });
  });

  const PHASES_ON_TASK: Property = {
    ...AREAS_ON_TASK,
    propertyId: 'phases-on-task',
    propertyDefinitionId: 'phases',
    displayName: 'Phases',
  };

  it.each([
    {
      name: 'another property',
      retarget: (state: PropertyEditorState): PropertyEditorState => ({
        ...state,
        targetProperty: PHASES_ON_TASK,
      }),
    },
    {
      name: 'other items',
      retarget: (state: PropertyEditorState): PropertyEditorState => ({
        ...state,
        selectedEntities: [{ ...TASK, id: 'other-task' }],
      }),
    },
  ])('starts over when it is reopened on $name', ({ retarget }) => {
    mocks.savedProperties = () => ({ data: [AREAS_ON_TASK, PHASES_ON_TASK] });
    const [state, setState] = createSignal<PropertyEditorState>({
      mode: 'direct',
      selectedEntities: [TASK],
      targetProperty: AREAS_ON_TASK,
    });
    const onSave = vi.fn();
    render(() => (
      <PropertyEditorDialog
        isOpen
        state={state()}
        onModeChange={() => {}}
        onTargetChange={() => {}}
        onClose={() => {}}
        onSave={onSave}
      />
    ));
    const field = screen.getByRole<HTMLInputElement>('textbox');

    fireEvent.keyDown(field, { key: 'ArrowDown' });
    setState(retarget);
    fireEvent.keyDown(field, { key: 'Enter' });

    expect(onSave).not.toHaveBeenCalled();
  });
});
