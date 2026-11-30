import { EntityPropertiesSection } from '@app/features/property/side-panel/properties';
import type { usePropertiesContext } from '@property/context/PropertiesContext';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { taskDefaultProperties } from './task-default-properties';

type PropertiesContext = ReturnType<typeof usePropertiesContext>;
const mocks = vi.hoisted(() => ({
  context: undefined as unknown as PropertiesContext,
  crmAccess: (() => true) as () => boolean,
  save: vi.fn(),
}));

vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => mocks.crmAccess(),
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
vi.mock('@property/context/PropertiesContext', () => ({
  PropertiesProvider: (
    props: PropertiesContext & { children: JSX.Element }
  ) => {
    mocks.context = props;
    return props.children;
  },
  usePropertiesContext: () => mocks.context,
}));
vi.mock('@property/editor/hooks/useAllProperties', () => ({
  useAllProperties: () => () => [],
}));
vi.mock('@property/hooks', () => ({
  useEntityProperties: () => ({
    properties: () => [],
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
    display: { name: () => 'Northwind', icon: () => null },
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
  const children = (props: { children?: JSX.Element }) => props.children;
  return {
    useProperty,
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

function renderTaskPanel() {
  render(() => (
    <EntityPropertiesSection
      entityId="task-1"
      entityType="TASK"
      canEdit
      showTags={false}
      defaultProperties={() => taskDefaultProperties(false)}
    />
  ));
}

beforeEach(() => {
  mocks.crmAccess = () => true;
  mocks.save.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

it('shows no Companies or Contacts rows to a member without CRM access, and shows them once access is granted', () => {
  const [crmAccess, setCrmAccess] = createSignal(false);
  mocks.crmAccess = crmAccess;
  renderTaskPanel();

  expect(screen.getByText('Project')).toBeTruthy();
  expect(screen.queryByRole('group', { name: 'Companies' })).toBeNull();
  expect(screen.queryByRole('group', { name: 'Contacts' })).toBeNull();

  setCrmAccess(true);
  expect(screen.getByRole('group', { name: 'Companies' })).toBeTruthy();
  expect(screen.getByRole('group', { name: 'Contacts' })).toBeTruthy();
});

it('shows empty Companies and Contacts rows that cannot be removed before they hold a value', () => {
  renderTaskPanel();

  expect(screen.getByRole('button', { name: 'Add Companies' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Add Contacts' })).toBeTruthy();
  expect(
    screen.queryByRole('button', { name: 'Remove from entity' })
  ).toBeNull();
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
