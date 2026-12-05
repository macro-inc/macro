import { initialTaskPinDefinitionIds } from '@app/features/task-composer/property-defaults';
import { captureTemplate } from '@app/features/templates/core/contents';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { usePropertySelection } from '@property/hooks/usePropertySelection';
import type { PropertyApiValues } from '@property/types';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { err, ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';

const mock = vi.hoisted(() => ({
  create: vi.fn(),
  failure: vi.fn(),
  track: vi.fn(),
  listProperties: vi.fn(),
  refetch: vi.fn(),
}));
vi.mock('@queries/task-create', async (importOriginal) => ({
  withDefaultStatus: (
    await importOriginal<typeof import('@queries/task-create')>()
  ).withDefaultStatus,
  createTask: mock.create,
  taskCreateId: (id?: string) => id ?? 'generated',
}));
vi.mock('@queries/auth', () => ({
  invalidateUserQuota: () => Promise.resolve(),
}));
vi.mock('@app/lib/analytics', () => ({
  // Flags read through PostHog (whole-day dates) are off.
  analytics: { track: mock.track, posthog: { isFeatureEnabled: () => false } },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mock.failure },
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@property/tags', () => ({ useLocalDocTags: vi.fn() }));
vi.mock('@queries/properties/definitions', () => ({
  useListPropertiesQuery: mock.listProperties,
}));
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => ({ isSuccess: true, data: [] }),
}));

import {
  createdTaskReferences,
  createTaskComposerProperties,
  createTaskWithProperties,
  taskComposerProjectValue,
  taskCreatePayload,
} from './taskComposerProperties';

afterEach(() => vi.clearAllMocks());

/** The task the server made, in `projectId` when given. */
function committed(
  projectId?: string,
  kind: 'committed' | 'committed-from-queue' = 'committed'
) {
  const task = {
    __typename: 'GraphqlSoupDocument',
    id: 'task',
    properties: projectId
      ? [
          {
            propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
            value: {
              __typename: 'GraphqlEntityReferencePropertyValue',
              references: [{ entityId: projectId, entityType: 'INITIATIVE' }],
            },
          },
        ]
      : [],
  };
  return ok({ kind, task });
}

const create = (projectId?: string, id?: string) =>
  createTaskWithProperties(
    'Ship it',
    '',
    projectId
      ? [[SYSTEM_PROPERTY_IDS.PROJECT, taskComposerProjectValue(projectId)]]
      : [],
    new Map(),
    vi.fn(),
    { id }
  );

it('creates the task under the caller id with its Project in one create', async () => {
  mock.create.mockResolvedValue(committed('project'));
  const created = await create('project', 'client-id');
  expect(created?.documentId).toBe('client-id');
  expect(mock.create).toHaveBeenCalledWith(
    expect.objectContaining({
      id: 'client-id',
      title: 'Ship it',
      properties: [
        expect.objectContaining({
          definitionId: SYSTEM_PROPERTY_IDS.PROJECT,
          input: {
            entityReference: expect.objectContaining({ entityId: 'project' }),
          },
        }),
      ],
    })
  );
  expect(mock.failure).not.toHaveBeenCalled();
  expect(mock.track).toHaveBeenCalledWith(
    'create_entity',
    expect.objectContaining({ entityId: 'client-id', projectId: 'project' })
  );
});

it('says so when the created task did not join its project', async () => {
  mock.create.mockResolvedValue(committed());
  expect((await create('project'))?.documentId).toBe('generated');
  expect(mock.failure).toHaveBeenCalledWith(
    expect.stringContaining('could not be added to the project')
  );
});

it('says so when a queued create did not join its project', async () => {
  mock.create.mockResolvedValue(committed(undefined, 'committed-from-queue'));
  expect((await create('project'))?.documentId).toBe('generated');
  expect(mock.failure).toHaveBeenCalledWith(
    expect.stringContaining('could not be added to the project')
  );
});

it('leaves out values that set nothing', async () => {
  mock.create.mockResolvedValue(committed());
  await createTaskWithProperties(
    'Ship it',
    '',
    [[SYSTEM_PROPERTY_IDS.DUE_DATE, { valueType: 'DATE', value: null }]],
    new Map(),
    vi.fn()
  );
  expect(mock.create.mock.calls[0]?.[0].properties).toEqual([]);
});

it.each([
  ['refused', err({ kind: 'refused', code: 'FORBIDDEN', message: 'no' })],
  ['failed', err({ kind: 'failed', error: new Error('offline') })],
])('reports a %s create as not made', async (_kind, result) => {
  mock.create.mockResolvedValue(result);
  const onCreated = vi.fn();
  const history = vi.fn();
  const created = await createTaskWithProperties(
    'Ship it',
    '',
    [],
    new Map(),
    history,
    { onCreated, showFailureToast: false }
  );
  expect(created).toBeNull();
  expect(onCreated).not.toHaveBeenCalled();
  expect(history).not.toHaveBeenCalled();
  expect(mock.failure).not.toHaveBeenCalled();
});

it('confirms a queued create whose task the cache could not give back', async () => {
  mock.create.mockResolvedValue(
    ok({ kind: 'committed-from-queue', task: undefined })
  );
  const created = await createTaskWithProperties(
    'Ship it',
    '',
    [],
    new Map(),
    vi.fn(),
    { id: 'queued-id' }
  );
  expect(created).toEqual({ documentId: 'queued-id', task: undefined });
  expect(mock.failure).not.toHaveBeenCalled();
});

it('counts only values the create sent', async () => {
  mock.create.mockResolvedValue(committed());
  await createTaskWithProperties(
    'Ship it',
    '',
    [[SYSTEM_PROPERTY_IDS.ASSIGNEES, { valueType: 'ENTITY', refs: [] }]],
    new Map(),
    vi.fn()
  );
  expect(mock.track).toHaveBeenCalledWith(
    'create_entity',
    expect.objectContaining({ hasAssignee: false })
  );
});

it('confirms creation before recording history', async () => {
  mock.create.mockResolvedValue(committed());
  const order: string[] = [];
  await createTaskWithProperties(
    'Ship it',
    '',
    [],
    new Map(),
    () => order.push('history'),
    { onCreated: () => order.push('created') }
  );
  expect(order).toEqual(['created', 'history']);
});

import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';
import {
  taskComposerVisiblePropertyIds,
  taskComposerWritableDefinitions,
  withoutTaskComposerTags,
} from './taskComposerProperties';

function definition(
  id: string,
  overrides: Partial<PropertyDefinition> = {}
): PropertyDefinition {
  return {
    id,
    display_name: id,
    data_type: 'STRING',
    is_metadata: false,
    is_system: false,
    is_multi_select: false,
    specific_entity_type: null,
    owner: { scope: 'system' },
    created_at: '',
    updated_at: '',
    ...overrides,
  };
}

it('keeps entity-reference targets while excluding metadata, tags, and database columns', () => {
  const definitions = [
    definition('assignees', {
      data_type: 'ENTITY',
      specific_entity_type: 'USER',
    }),
    definition('companies', {
      data_type: 'ENTITY',
      specific_entity_type: 'COMPANY',
    }),
    definition('contacts', {
      data_type: 'ENTITY',
      specific_entity_type: 'CONTACT',
    }),
    definition('project', {
      data_type: 'ENTITY',
      specific_entity_type: 'INITIATIVE',
    }),
    definition('metadata', { is_metadata: true }),
    definition('tag', { data_type: 'TAG' }),
    definition('tag-set'),
    definition('column', { owner: { scope: 'database', database_id: 'db' } }),
  ];
  expect(
    taskComposerWritableDefinitions(definitions, new Set(['tag-set'])).map(
      (d) => d.id
    )
  ).toEqual(['assignees', 'companies', 'contacts', 'project']);
});

it('captures and pins host-controlled fields without adding duplicate property pills', () => {
  mock.listProperties.mockReturnValue({
    isSuccess: true,
    data: [
      definition('status'),
      definition('companies', { data_type: 'ENTITY' }),
      definition('contacts', { data_type: 'ENTITY' }),
    ],
    refetch: mock.refetch,
  });
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({
      initialValues: {
        companies: {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'company', entity_type: 'COMPANY' }],
        },
      },
      initialVisiblePropertyIds: ['status'],
      hiddenPropertyIds: ['companies', 'contacts'],
      allDefinitions: true,
    }),
    dispose,
  }));
  try {
    expect(
      composer.availableProperties().map((property) => property.id)
    ).toEqual(['status']);
    const available = new Set(
      composer.writableProperties().map((property) => property.id)
    );
    composer.setPropertyValues('contacts', { valueType: 'ENTITY', refs: null });
    const ids = composer.selectedPropertyIds();
    const captured = captureTemplate(
      {
        propertyIds: ids,
        propertyDefaults: structuredClone(unwrap(composer.propertyValues)),
        descriptionMarkdown: '',
      },
      available
    );
    expect(captured.propertyIds).toEqual(['status', 'companies', 'contacts']);
    expect(captured.propertyDefaults.companies).toEqual({
      valueType: 'ENTITY',
      refs: [{ entity_id: 'company', entity_type: 'COMPANY' }],
    });
    expect(initialTaskPinDefinitionIds(ids, available, ['status'])).toEqual([
      'status',
      'companies',
      'contacts',
    ]);
    expect(composer.visiblePropertyIds()).toEqual(['status']);
    expect(
      composer.properties().map((property) => property.propertyDefinitionId)
    ).toEqual(['status']);
  } finally {
    dispose();
  }
});

it('replaces a date when its time is removed, so the draft and its pill hold no time', async () => {
  mock.listProperties.mockReturnValue({
    isSuccess: true,
    data: [definition('due', { data_type: 'DATE' })],
    refetch: mock.refetch,
  });
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({ initialValues: {} }),
    dispose,
  }));
  try {
    const due = composer.draftProperty('due');
    if (!due) throw new Error('Missing due property');
    await composer.saveHandler.saveProperty(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 24, 5),
      hasTime: true,
    });
    await composer.saveHandler.saveProperty(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 24),
    });
    expect(unwrap(composer.propertyValues).due).toEqual({
      valueType: 'DATE',
      value: new Date(2026, 10, 24),
    });
    expect(composer.draftProperty('due')).not.toHaveProperty('hasTime', true);
  } finally {
    dispose();
  }
});

it('keeps context order, ignores unavailable ids and deduplicates selected properties', () => {
  const definitions = [definition('a'), definition('b')];
  expect(
    taskComposerVisiblePropertyIds(['b', 'missing', 'b', 'a'], definitions)
  ).toEqual(['b', 'a']);
  expect(taskComposerVisiblePropertyIds([], definitions)).toEqual([]);
});

it('clears tag sets without clearing arbitrary single-select values', () => {
  const values = {
    tag: { valueType: 'SELECT_STRING' as const, values: ['red'] },
    custom: { valueType: 'SELECT_STRING' as const, values: ['active'] },
  };
  expect(withoutTaskComposerTags(values, new Set(['tag']))).toEqual({
    custom: values.custom,
  });
  expect(values.tag.values).toEqual(['red']);
});

it('lets a draft add Project when its preset omits it without changing entity panels', () => {
  createRoot((dispose) => {
    const project = toPropertyDefinitionDomain(
      definition(SYSTEM_PROPERTY_IDS.PROJECT)
    );
    const [existingIds, setExistingIds] = createSignal<string[]>([]);
    const draft = usePropertySelection(
      existingIds,
      () => [project],
      undefined,
      () => true
    );
    const panel = usePropertySelection(
      () => [],
      () => [project]
    );
    expect(draft.filteredProperties()).toEqual([project]);
    expect(panel.filteredProperties()).toEqual([]);
    setExistingIds([project.id]);
    expect(draft.filteredProperties()).toEqual([]);
    dispose();
  });
});

it('converts an arbitrary added single-select property with its definition', async () => {
  mock.create.mockResolvedValue(committed());
  await createTaskWithProperties(
    'Task',
    '',
    [['custom', { valueType: 'SELECT_STRING', values: ['chosen'] }]],
    new Map([['custom', definition('custom', { data_type: 'SELECT_STRING' })]]),
    vi.fn()
  );
  expect(mock.create).toHaveBeenCalledWith(
    expect.objectContaining({
      properties: [
        expect.objectContaining({
          definitionId: 'custom',
          input: { selectOption: 'chosen' },
        }),
      ],
    })
  );
});

it('retains a created single-select definition when the definition query fails', async () => {
  mock.create.mockResolvedValue(committed());
  mock.refetch.mockResolvedValue({
    isError: true,
    error: new Error('Definition refresh failed'),
  });
  mock.listProperties.mockReturnValue({
    isSuccess: false,
    data: [],
    refetch: mock.refetch,
  });
  const created = {
    definition: definition('created-select', { data_type: 'SELECT_STRING' }),
    property_options: [
      {
        id: 'chosen',
        property_definition_id: 'created-select',
        value: { type: 'string' as const, value: 'Chosen' },
        display_order: 0,
        color: null,
        created_at: '',
        updated_at: '',
      },
    ],
  };
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({
      initialValues: {},
      initialVisiblePropertyIds: [],
      allDefinitions: true,
    }),
    dispose,
  }));

  try {
    await composer.addProperty(created.definition.id, created);
    composer.setPropertyValues(created.definition.id, {
      valueType: 'SELECT_STRING',
      values: ['chosen'],
    });
    expect(composer.properties()[0]).toMatchObject({
      propertyDefinitionId: 'created-select',
      value: ['chosen'],
      isMultiSelect: false,
    });
    await createTaskWithProperties(
      'Task',
      '',
      Object.entries(composer.propertyValues),
      composer.createDefinitions(),
      vi.fn()
    );
    expect(mock.create).toHaveBeenCalledWith(
      expect.objectContaining({
        properties: [
          expect.objectContaining({
            definitionId: 'created-select',
            input: { selectOption: 'chosen' },
          }),
        ],
      })
    );
    expect(mock.refetch).not.toHaveBeenCalled();
  } finally {
    dispose();
  }
});

it('holds a value for a property the host edits itself without giving it a pill', async () => {
  mock.listProperties.mockReturnValue({
    isSuccess: true,
    data: [
      definition(SYSTEM_PROPERTY_IDS.CONTACTS, { data_type: 'ENTITY' }),
      definition('notes'),
    ],
    refetch: mock.refetch,
  });
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({
      initialValues: {},
      initialVisiblePropertyIds: [],
      hiddenPropertyIds: [SYSTEM_PROPERTY_IDS.CONTACTS],
      allDefinitions: true,
    }),
    dispose,
  }));

  try {
    await composer.addProperty(SYSTEM_PROPERTY_IDS.CONTACTS);
    await composer.addProperty('notes');
    expect(composer.visiblePropertyIds()).toEqual(['notes']);

    const contact = {
      valueType: 'ENTITY' as const,
      refs: [{ entity_type: 'CONTACT' as const, entity_id: 'contact-1' }],
    };
    composer.setPropertyValues(SYSTEM_PROPERTY_IDS.CONTACTS, contact);
    expect(composer.propertyValues[SYSTEM_PROPERTY_IDS.CONTACTS]).toEqual(
      contact
    );
    expect(
      composer.properties().map((property) => property.propertyDefinitionId)
    ).toEqual(['notes']);
  } finally {
    dispose();
  }
});

it('gives editors the draft value of a property the host edits itself', async () => {
  mock.listProperties.mockReturnValue({
    isSuccess: true,
    data: [
      definition(SYSTEM_PROPERTY_IDS.CONTACTS, { data_type: 'ENTITY' }),
      definition('notes'),
    ],
    refetch: mock.refetch,
  });
  const linked = [{ entity_type: 'CONTACT' as const, entity_id: 'contact-1' }];
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({
      initialValues: {
        [SYSTEM_PROPERTY_IDS.CONTACTS]: { valueType: 'ENTITY', refs: linked },
      },
      initialVisiblePropertyIds: ['notes'],
      hiddenPropertyIds: [SYSTEM_PROPERTY_IDS.CONTACTS],
      allDefinitions: true,
    }),
    dispose,
  }));

  try {
    // An editor opened on the hidden property replaces its whole value, so it
    // has to start from the contacts the draft already links.
    expect(
      composer
        .draftProperties()
        .map((property) => [property.propertyDefinitionId, property.value])
    ).toEqual([
      ['notes', null],
      [SYSTEM_PROPERTY_IDS.CONTACTS, linked],
    ]);
    expect(
      composer.properties().map((property) => property.propertyDefinitionId)
    ).toEqual(['notes']);
  } finally {
    dispose();
  }
});

it('lets the composer own failed-create feedback without silencing other callers', async () => {
  mock.create.mockResolvedValue(
    err({ kind: 'failed', error: new Error('offline') })
  );
  expect(
    await createTaskWithProperties('Draft', '', [], new Map(), vi.fn(), {
      showFailureToast: false,
    })
  ).toBeNull();
  expect(mock.failure).not.toHaveBeenCalled();
  expect(await create()).toBeNull();
  expect(mock.failure).toHaveBeenCalledExactlyOnceWith('Failed to create Task');
});

it('sends creation-time pin definitions without assigning empty properties', async () => {
  mock.create.mockResolvedValue(committed());
  await createTaskWithProperties('Blank field', '', [], new Map(), vi.fn(), {
    pinnedPropertyDefinitionIds: ['empty-custom-definition'],
  });
  expect(mock.create).toHaveBeenCalledWith(
    expect.objectContaining({
      pinnedPropertyDefinitionIds: ['empty-custom-definition'],
      properties: [],
    })
  );
});

it('keeps a message source through composer edits and the task create payload', async () => {
  mock.create.mockResolvedValue(committed());
  mock.listProperties.mockReturnValue({
    isSuccess: true,
    data: [definition(SYSTEM_PROPERTY_IDS.SOURCE, { data_type: 'ENTITY' })],
  });
  const { composer, dispose } = createRoot((dispose) => ({
    composer: createTaskComposerProperties({
      initialValues: {
        [SYSTEM_PROPERTY_IDS.SOURCE]: {
          valueType: 'ENTITY',
          refs: [
            {
              entity_type: 'CHANNEL',
              entity_id: 'channel',
              specific_message_id: 'reply',
            },
          ],
        },
      },
      initialVisiblePropertyIds: [SYSTEM_PROPERTY_IDS.SOURCE],
    }),
    dispose,
  }));
  try {
    const source = composer.properties()[0];
    await composer.saveHandler.saveProperty(source, {
      valueType: 'ENTITY',
      refs: [
        {
          entity_type: 'CHANNEL',
          entity_id: 'channel',
          specific_message_id: 'reply',
        },
      ],
    });
    await createTaskWithProperties(
      'Task',
      '',
      Object.entries(composer.propertyValues),
      composer.createDefinitions(),
      vi.fn()
    );
    expect(mock.create).toHaveBeenLastCalledWith(
      expect.objectContaining({
        properties: [
          expect.objectContaining({
            definitionId: SYSTEM_PROPERTY_IDS.SOURCE,
            input: {
              entityReference: {
                entityType: 'CHANNEL',
                entityId: 'channel',
                specificMessageId: 'reply',
              },
            },
          }),
        ],
      })
    );
    await composer.saveHandler.saveProperty(source, {
      valueType: 'ENTITY',
      refs: [{ entity_type: 'DOCUMENT', entity_id: 'request' }],
    });
    await createTaskWithProperties(
      'Task',
      '',
      Object.entries(composer.propertyValues),
      composer.createDefinitions(),
      vi.fn()
    );
    expect(mock.create).toHaveBeenLastCalledWith(
      expect.objectContaining({
        properties: [
          expect.objectContaining({
            definitionId: SYSTEM_PROPERTY_IDS.SOURCE,
            input: {
              entityReference: {
                entityType: 'DOCUMENT',
                entityId: 'request',
                specificMessageId: null,
              },
            },
          }),
        ],
      })
    );
    await composer.saveHandler.saveProperty(source, {
      valueType: 'ENTITY',
      refs: null,
    });
    await createTaskWithProperties(
      'Task',
      '',
      Object.entries(composer.propertyValues),
      composer.createDefinitions(),
      vi.fn()
    );
    expect(mock.create).toHaveBeenLastCalledWith(
      expect.objectContaining({ properties: [] })
    );
  } finally {
    dispose();
  }
});

it('reports an id the server refused as taken, and only that refusal', async () => {
  const refusals = [
    { kind: 'refused', code: 'CONFLICT', message: 'taken' },
    { kind: 'refused', code: 'INVALID', message: 'bad' },
    { kind: 'failed', error: new Error('offline') },
  ];
  const spent = refusals.map(() => vi.fn());
  for (const [index, refusal] of refusals.entries()) {
    mock.create.mockResolvedValueOnce(err(refusal));
    expect(
      await createTaskWithProperties('Draft', '', [], new Map(), vi.fn(), {
        showFailureToast: false,
        onIdSpent: spent[index],
      })
    ).toBeNull();
  }
  expect(spent.map((onIdSpent) => onIdSpent.mock.calls.length)).toEqual([
    1, 0, 0,
  ]);
});

it('matches a created task reference whatever the case of its id', () => {
  const id = '0193A1B2-C3D4-7E5F-8A9B-0C1D2E3F4A5B';
  const created = committed(id.toLowerCase())._unsafeUnwrap().task;
  expect(
    createdTaskReferences(created as never, SYSTEM_PROPERTY_IDS.PROJECT, id)
  ).toBe(true);
  expect(
    createdTaskReferences(
      created as never,
      SYSTEM_PROPERTY_IDS.PROJECT,
      'another'
    )
  ).toBe(false);
});

it('gives a create the same payload whatever empty values its draft holds', () => {
  const due = new Date('2026-12-03T00:00:00Z');
  const empty = taskCreatePayload('Ship it', '', [], new Map());
  expect(
    taskCreatePayload(
      'Ship it',
      '',
      [[SYSTEM_PROPERTY_IDS.DUE_DATE, { valueType: 'DATE', value: null }]],
      new Map()
    )
  ).toBe(empty);
  expect(
    taskCreatePayload(
      'Ship it',
      '',
      [[SYSTEM_PROPERTY_IDS.DUE_DATE, { valueType: 'DATE', value: due }]],
      new Map()
    )
  ).not.toBe(empty);
});

it('gives a create the same payload whether Not started was chosen or defaulted', () => {
  const status: [string, PropertyApiValues] = [
    SYSTEM_PROPERTY_IDS.STATUS,
    {
      valueType: 'SELECT_STRING',
      values: [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED],
    },
  ];
  const due: [string, PropertyApiValues] = [
    SYSTEM_PROPERTY_IDS.DUE_DATE,
    { valueType: 'DATE', value: new Date('2026-12-03T00:00:00Z') },
  ];
  expect(taskCreatePayload('Ship it', '', [status, due], new Map())).toBe(
    taskCreatePayload('Ship it', '', [due], new Map())
  );
});
