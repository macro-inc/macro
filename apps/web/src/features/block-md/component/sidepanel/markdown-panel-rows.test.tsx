import { CRM_RECORD_PROPERTY_ORDER } from '@app/features/crm/crm-record-properties';
import { EntityPropertiesSection } from '@app/features/property/side-panel/properties';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { EntityProperty, Property } from '@property/types';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { closePropertyEditor } from '../../../property/editor/state/propertyEditor';
import { useMarkdownPanelRows } from './markdown-panel-rows';

type AccessState = 'pending' | 'allowed' | 'denied' | 'error';
type TeamQuery = { isPending: boolean; data: unknown };
const mocks = vi.hoisted(() => ({
  access: (() => 'allowed') as () => string,
  signedIn: (() => true) as () => boolean,
  team: (() => ({ isPending: true, data: undefined })) as () => {
    isPending: boolean;
    data: unknown;
  },
  properties: (() => []) as () => Property[],
  pins: [] as string[],
  save: vi.fn(),
  addProperty: undefined as
    | { selectorHiddenDefinitionIds: () => string[] }
    | undefined,
}));
// The open Add property popover; tests read what it leaves out.
vi.mock('@property/component/add-property/AddPropertyPopover', async () => {
  const { usePropertiesContext } = await import(
    '@property/context/PropertiesContext'
  );
  const { Show } = await import('solid-js');
  return {
    AddPropertyPopover: (props: { open: boolean }) => {
      const ctx = usePropertiesContext();
      return (
        <Show when={props.open}>
          {(() => {
            mocks.addProperty = ctx;
            return null;
          })()}
        </Show>
      );
    },
  };
});

vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAuthority: {
    allowed: () => mocks.access() === 'allowed',
    provenAllowed: () => mocks.access() === 'allowed',
    state: () => mocks.access(),
  },
  crmAccessAllowed: () => mocks.access() !== 'denied',
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    get isPending() {
      return mocks.team().isPending;
    },
    get data() {
      return mocks.team().data;
    },
  }),
}));
vi.mock('@core/context/user', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/context/user')>()),
  useIsAuthenticated: () => () => mocks.signedIn(),
}));
vi.mock('@components/app/side-panel/SidePanel', () => ({
  SidePanel: {
    Grid: (props: { children: JSX.Element }) => <div>{props.children}</div>,
    Loading: () => null,
  },
}));
vi.mock('@core/auth', () => ({ useIsAuthenticated: () => () => true }));
vi.mock('@core/component/DocumentPreview', () => ({
  PopupPreview: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/core/BlockLink', () => ({
  openDocument: vi.fn(),
}));
vi.mock('@core/constant/allBlocks', () => ({ itemToBlockName: vi.fn() }));
vi.mock('@core/util/useSplitNavigationHandler', () => ({
  useSplitNavigationHandler: () => ({}),
}));
vi.mock('@property/component/modal', () => ({ Modals: () => null }));
vi.mock('@property/component/propertyValue/PropertyValueIcon', () => ({
  PropertyValueIcon: () => null,
}));
vi.mock('@property/editor/hooks/useAllProperties', () => ({
  useAllProperties: () => () => [],
}));
vi.mock('@property/hooks', () => ({
  useEntityProperties: () => ({
    properties: () => mocks.properties(),
    isLoading: () => false,
    error: () => undefined,
    refetch: vi.fn(),
    isCacheMaintained: () => true,
    addProperty: vi.fn(),
    removeProperty: vi.fn(),
  }),
  usePropertyEntityDisplay: () => ({
    name: () => undefined,
    icon: () => null,
    isLoading: () => false,
    linkParams: () => undefined,
    nativeProjectId: () => undefined,
    blockOrFileType: () => null,
  }),
}));
vi.mock('@property/hooks/usePropertyEntityLink', () => ({
  usePropertyEntityLink: () => ({
    display: {
      name: () => 'Northwind',
      icon: () => null,
      isLoading: () => false,
    },
    canOpen: () => true,
    open: vi.fn(),
  }),
}));
vi.mock('@property/tags', () => ({
  isTaggableEntityType: () => false,
  TagsRow: () => null,
}));
vi.mock('@property/utils', async () => {
  const guards = await import('@property/utils/typeGuards');
  return { hasValue: guards.hasValue, getEntityValues: guards.getEntityValues };
});
vi.mock('@queries/preview', () => ({
  isAccessiblePreviewItem: vi.fn(),
  useItemPreview: vi.fn(),
}));
vi.mock('@queries/properties/entity', () => ({
  useBulkSaveEntityPropertiesMutation: () => ({ mutateAsync: mocks.save }),
}));
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => ({ isSuccess: true, data: [] }),
}));
vi.mock(
  '@app/features/property/side-panel/properties/entity-collection-drop',
  () => ({
    createEntityCollectionDropTarget: () => undefined,
  })
);
// The real root owns the picker's open state and its save. The pill and the
// picker are stand-ins: the picker picks one company, as the real one would.
vi.mock('@property', async () => {
  const { Root } = await import('@property/core/Root');
  const { useProperty } = await import('@property/core/context');
  const identifiers = await import('@property/identifiers');
  const children = (props: { children?: JSX.Element }) => props.children;
  return {
    useProperty,
    ...identifiers,
    Property: {
      Root,
      Tooltip: children,
      Icon: () => null,
      Pill: (props: { children?: JSX.Element }) => (
        <button type="button">{props.children}</button>
      ),
      Text: () => null,
      Caret: () => null,
      Empty: (props: { label: JSX.Element }) => <span>{props.label}</span>,
      PopoverEditor: () => {
        const ctx = useProperty();
        return (
          <button
            type="button"
            hidden={!ctx.editorOpen()}
            onClick={() =>
              ctx.onSave?.(ctx.property(), {
                valueType: 'ENTITY',
                refs: [{ entity_id: 'company-1', entity_type: 'COMPANY' }],
              })
            }
          >
            {`Pick in ${ctx.property().displayName}`}
          </button>
        );
      },
    },
  };
});

function teamQuery(crmEnabled: boolean): TeamQuery {
  return {
    isPending: false,
    data: { team: { id: 'team-1', crm_enabled: crmEnabled }, members: [] },
  };
}

function TaskPanel(props: { kind?: 'task' | 'document' }) {
  const isTask = () => props.kind !== 'document';
  const rows = useMarkdownPanelRows(isTask, () => false);
  const [pins, setPins] = createSignal<string[]>(mocks.pins);
  return (
    <EntityPropertiesSection
      pinnedPropertyIds={pins}
      onPropertyPinned={(id) => setPins((current) => [...current, id])}
      onPropertyUnpinned={(id) =>
        setPins((current) => current.filter((pinned) => pinned !== id))
      }
      entityId={isTask() ? 'task-1' : 'document-1'}
      entityType={isTask() ? 'TASK' : 'DOCUMENT'}
      canEdit
      showTags={false}
      pinnedPropertyDefinitionOrder={CRM_RECORD_PROPERTY_ORDER}
      {...rows}
    />
  );
}

function renderTaskPanel() {
  render(() => <TaskPanel />);
}

function renderDocumentPanel() {
  render(() => <TaskPanel kind="document" />);
}

function collection(
  definitionId: string,
  displayName: string,
  value: EntityProperty['value'] = null
): EntityProperty {
  return {
    propertyId: `instance-${displayName}`,
    propertyDefinitionId: definitionId,
    displayName,
    valueType: 'ENTITY',
    specificEntityType: null,
    isMultiSelect: true,
    value,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
  };
}

function rowNames() {
  return screen
    .getAllByRole('group', { hidden: true })
    .map((group) => group.getAttribute('aria-label'));
}

function expectNoCrmRows() {
  expect(screen.getByText('Project')).toBeTruthy();
  expect(screen.queryByRole('group', { name: 'Companies' })).toBeNull();
  expect(screen.queryByRole('group', { name: 'Contacts' })).toBeNull();
}

beforeEach(() => {
  mocks.access = () => 'allowed';
  mocks.signedIn = () => true;
  mocks.team = () => teamQuery(true);
  mocks.properties = () => [];
  mocks.pins = [];
  mocks.save.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  closePropertyEditor();
  mocks.addProperty = undefined;
  cleanup();
});

it.each([
  {
    viewer: 'a person in no team',
    setup: () => {
      mocks.team = () => ({ isPending: false, data: null });
    },
  },
  {
    viewer: 'a member of a team without CRM',
    setup: () => {
      mocks.team = () => teamQuery(false);
    },
  },
  {
    viewer: 'a member whose CRM access is still being checked',
    setup: () => {
      mocks.access = () => 'pending';
    },
  },
  {
    viewer: 'a member whose CRM access check failed',
    setup: () => {
      mocks.access = () => 'error';
    },
  },
  {
    viewer: 'a member denied CRM access',
    setup: () => {
      mocks.access = () => 'denied';
    },
  },
  {
    viewer: 'a signed-out viewer',
    setup: () => {
      mocks.signedIn = () => false;
    },
  },
  {
    viewer: 'a member whose team is still loading',
    setup: () => {
      mocks.team = () => ({ isPending: true, data: undefined });
    },
  },
])('shows no Companies or Contacts rows to $viewer', ({ setup }) => {
  setup();
  renderTaskPanel();

  expectNoCrmRows();
});

it('shows the Companies and Contacts rows once CRM access is proven', () => {
  const [access, setAccess] = createSignal<AccessState>('pending');
  mocks.access = access;
  renderTaskPanel();
  expectNoCrmRows();

  setAccess('allowed');
  expect(screen.getByRole('group', { name: 'Companies' })).toBeTruthy();
  expect(screen.getByRole('group', { name: 'Contacts' })).toBeTruthy();

  setAccess('denied');
  expectNoCrmRows();
});

it('shows the Companies and Contacts rows once the team loads', () => {
  const [team, setTeam] = createSignal<TeamQuery>({
    isPending: true,
    data: undefined,
  });
  mocks.team = team;
  renderTaskPanel();
  expectNoCrmRows();

  setTeam(teamQuery(true));
  expect(screen.getByRole('group', { name: 'Companies' })).toBeTruthy();
  expect(screen.getByRole('group', { name: 'Contacts' })).toBeTruthy();
});

it('leaves Companies and Contacts out of Add property on a task that shows their rows', async () => {
  renderTaskPanel();

  await fireEvent.click(screen.getByRole('button', { name: 'Add property' }));

  expect(mocks.addProperty?.selectorHiddenDefinitionIds()).toEqual(
    expect.arrayContaining([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ])
  );
});

it('leaves Companies and Contacts out of Add property for someone who cannot use CRM', async () => {
  mocks.access = () => 'pending';
  renderTaskPanel();

  await fireEvent.click(screen.getByRole('button', { name: 'Add property' }));

  expect(mocks.addProperty?.selectorHiddenDefinitionIds()).toEqual(
    expect.arrayContaining([
      SYSTEM_PROPERTY_IDS.PROJECT,
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ])
  );
});

it.each([
  ['denied CRM access', () => (mocks.access = () => 'denied')],
  ['in a team without CRM', () => (mocks.team = () => teamQuery(false))],
])(
  'shows no Companies or Contacts rows that hold or held a value to a member %s, and keeps the values',
  (_viewer, setup) => {
    setup();
    mocks.properties = () => [
      collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
        { entity_id: 'company-1', entity_type: 'COMPANY' },
      ]),
      // Set once and emptied: the row is stored with no value.
      collection(SYSTEM_PROPERTY_IDS.CONTACTS, 'Contacts', null),
      collection('00000000-0000-4000-8000-000000000099', 'Related items'),
    ];
    renderTaskPanel();

    expectNoCrmRows();
    expect(screen.getByRole('group', { name: 'Related items' })).toBeTruthy();
    expect(screen.queryByText('Northwind')).toBeNull();
    expect(mocks.save).not.toHaveBeenCalled();
  }
);

it('shows the set and emptied Companies and Contacts rows again once CRM access is proven', () => {
  const [access, setAccess] = createSignal<AccessState>('denied');
  mocks.access = access;
  mocks.properties = () => [
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
      { entity_id: 'company-1', entity_type: 'COMPANY' },
    ]),
    collection(SYSTEM_PROPERTY_IDS.CONTACTS, 'Contacts', null),
  ];
  renderTaskPanel();
  expectNoCrmRows();

  setAccess('allowed');

  expect(screen.getByRole('group', { name: 'Companies' })).toBeTruthy();
  expect(screen.getByText('Northwind')).toBeTruthy();
  expect(screen.getByRole('group', { name: 'Contacts' })).toBeTruthy();
});

it('returns a Companies or Contacts row whose last value was removed to its plain empty row, with nothing to remove', () => {
  mocks.properties = () => [
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', null),
    collection(SYSTEM_PROPERTY_IDS.CONTACTS, 'Contacts', []),
    collection('00000000-0000-4000-8000-000000000099', 'Related items'),
  ];
  renderTaskPanel();

  const removeAction = { name: 'Remove from entity', hidden: true };
  for (const name of ['Companies', 'Contacts']) {
    const row = screen.getByRole('group', { name });
    expect(
      within(row).getByRole('button', { name: `Add ${name}` })
    ).toBeTruthy();
    expect(within(row).queryByRole('button', removeAction)).toBeNull();
  }
  // A property added through Add property and left empty can still go.
  expect(
    within(screen.getByRole('group', { name: 'Related items' })).getByRole(
      'button',
      removeAction
    )
  ).toBeTruthy();
});

it('shows empty Companies and Contacts rows that cannot be removed before they hold a value', () => {
  renderTaskPanel();

  expect(screen.getByRole('button', { name: 'Add Companies' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Add Contacts' })).toBeTruthy();
  expect(
    screen.queryByRole('button', { name: 'Remove from entity' })
  ).toBeNull();
});

it('offers no pin on a Companies row whose last value was removed, as on the empty row, until it is pinned', async () => {
  mocks.properties = () => [
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', null),
    collection(SYSTEM_PROPERTY_IDS.CONTACTS, 'Contacts', null),
    collection('00000000-0000-4000-8000-000000000099', 'Related items'),
  ];
  // Pinned while it held a value: it can still be unpinned.
  mocks.pins = ['instance-Contacts'];
  renderTaskPanel();

  const pin = { name: 'Pin below title', hidden: true };
  const unpin = { name: 'Unpin from title', hidden: true };
  const companies = screen.getByRole('group', { name: 'Companies' });
  expect(within(companies).queryByRole('button', pin)).toBeNull();
  expect(
    within(screen.getByRole('group', { name: 'Related items' })).getByRole(
      'button',
      pin
    )
  ).toBeTruthy();

  const contacts = screen.getByRole('group', { name: 'Contacts' });
  await fireEvent.click(within(contacts).getByRole('button', unpin));
  expect(within(contacts).queryByRole('button', unpin)).toBeNull();
  expect(within(contacts).queryByRole('button', pin)).toBeNull();
});

it('offers a pin on a Companies row that holds a value', () => {
  mocks.properties = () => [
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
      { entity_id: 'company-1', entity_type: 'COMPANY' },
    ]),
  ];
  renderTaskPanel();

  expect(
    within(screen.getByRole('group', { name: 'Companies' })).getByRole(
      'button',
      { name: 'Pin below title', hidden: true }
    )
  ).toBeTruthy();
});

it('writes the Companies property when a company is picked from its empty row', async () => {
  renderTaskPanel();

  await fireEvent.click(screen.getByRole('button', { name: 'Add Companies' }));
  // The open picker is modal, which hides the rest of the page.
  const pick = screen.getByText('Pick in Companies');
  expect(pick.hidden).toBe(false);
  await fireEvent.click(pick);

  await vi.waitFor(() => expect(mocks.save).toHaveBeenCalledOnce());
  const [{ properties }] = mocks.save.mock.calls[0] as [
    {
      properties: {
        entityId: string;
        entityType: string;
        property: Property;
        apiValues: unknown;
      }[];
    },
  ];
  expect(properties).toHaveLength(1);
  expect(properties[0].entityId).toBe('task-1');
  expect(properties[0].entityType).toBe('TASK');
  expect(properties[0].property.propertyDefinitionId).toBe(
    SYSTEM_PROPERTY_IDS.COMPANIES
  );
  expect(properties[0].apiValues).toEqual({
    valueType: 'ENTITY',
    refs: [{ entity_id: 'company-1', entity_type: 'COMPANY' }],
  });
  expect(await screen.findByText('Northwind')).toBeTruthy();
});

it('keeps Companies and Contacts above the other list rows, and swaps a placeholder for the saved row in place', () => {
  const [properties, setProperties] = createSignal<Property[]>([
    collection('00000000-0000-4000-8000-000000000099', 'Related items'),
    collection(SYSTEM_PROPERTY_IDS.SUBTASKS, 'Subtasks'),
  ]);
  mocks.properties = properties;
  renderTaskPanel();

  expect(rowNames()).toEqual([
    'Companies',
    'Contacts',
    'Related items',
    'Subtasks',
  ]);
  const companies = screen.getByRole('group', { name: 'Companies' });

  setProperties([
    ...properties(),
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
      { entity_id: 'company-1', entity_type: 'COMPANY' },
    ]),
  ]);

  expect(rowNames()).toEqual([
    'Companies',
    'Contacts',
    'Related items',
    'Subtasks',
  ]);
  expect(screen.getByRole('group', { name: 'Companies' })).toBe(companies);
  expect(screen.getByText('Northwind')).toBeTruthy();
  const removeAction = { name: 'Remove from entity', hidden: true };
  expect(within(companies).getByRole('button', removeAction)).toBeTruthy();
  expect(
    within(screen.getByRole('group', { name: 'Contacts' })).queryByRole(
      'button',
      removeAction
    )
  ).toBeNull();
});

it.each([
  ['denied CRM access', () => (mocks.access = () => 'denied')],
  ['in a team without CRM', () => (mocks.team = () => teamQuery(false))],
])(
  'shows a member %s no Companies or Contacts rows on a plain document that holds them, and keeps the values',
  (_viewer, setup) => {
    setup();
    mocks.properties = () => [
      collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
        { entity_id: 'company-1', entity_type: 'COMPANY' },
      ]),
      collection(SYSTEM_PROPERTY_IDS.CONTACTS, 'Contacts', null),
      collection('00000000-0000-4000-8000-000000000099', 'Related items'),
    ];
    renderDocumentPanel();

    expect(screen.queryByRole('group', { name: 'Companies' })).toBeNull();
    expect(screen.queryByRole('group', { name: 'Contacts' })).toBeNull();
    expect(screen.queryByText('Northwind')).toBeNull();
    expect(screen.getByRole('group', { name: 'Related items' })).toBeTruthy();
    expect(mocks.save).not.toHaveBeenCalled();
  }
);

it('shows a plain document the Companies it holds once CRM access is proven, and no empty CRM rows', () => {
  const [access, setAccess] = createSignal<AccessState>('denied');
  mocks.access = access;
  mocks.properties = () => [
    collection(SYSTEM_PROPERTY_IDS.COMPANIES, 'Companies', [
      { entity_id: 'company-1', entity_type: 'COMPANY' },
    ]),
  ];
  renderDocumentPanel();
  expect(screen.queryByRole('group', { name: 'Companies' })).toBeNull();

  setAccess('allowed');

  expect(screen.getByRole('group', { name: 'Companies' })).toBeTruthy();
  expect(screen.getByText('Northwind')).toBeTruthy();
  // A document gets no empty rows: only what it holds.
  expect(screen.queryByRole('group', { name: 'Contacts' })).toBeNull();
  expect(screen.queryByText('Project')).toBeNull();
});

it("leaves Companies and Contacts out of a plain document's Add property for someone who cannot use CRM", async () => {
  mocks.access = () => 'denied';
  renderDocumentPanel();

  await fireEvent.click(screen.getByRole('button', { name: 'Add property' }));

  const hidden = mocks.addProperty?.selectorHiddenDefinitionIds() ?? [];
  expect(hidden).toEqual(
    expect.arrayContaining([
      SYSTEM_PROPERTY_IDS.COMPANIES,
      SYSTEM_PROPERTY_IDS.CONTACTS,
    ])
  );
  expect(hidden).not.toContain(SYSTEM_PROPERTY_IDS.PROJECT);
});
