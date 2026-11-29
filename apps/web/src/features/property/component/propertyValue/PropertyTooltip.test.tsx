import type { PreviewItem } from '@queries/preview/types';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '../../identifiers';
import type { DateProperty, EntityProperty } from '../../types';
import { TaskStatusBlockers } from '../../views/task-status-blockers';
import { PropertyTooltip } from './PropertyTooltip';

afterEach(cleanup);
const previews = vi.hoisted(() => ({
  values: new Map<string, PreviewItem>(),
  reads: vi.fn(),
}));
const save = vi.hoisted(() => vi.fn(async () => {}));
const openDocument = vi.hoisted(() => vi.fn());
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({}),
}));
vi.mock('@core/component/LexicalMarkdown/component/core/BlockLink', () => ({
  openDocument,
}));
vi.mock('@app/features/projects/open-project', () => ({
  openProject: vi.fn(),
}));
vi.mock('@property/hooks/usePropertyEntityDisplay', () => ({
  usePropertyEntityDisplay: () => ({
    nativeProjectId: () => undefined,
    blockOrFileType: () => 'task',
    linkParams: () => undefined,
  }),
}));
const dependencyProperty: EntityProperty = {
  propertyId: 'dependency-assignment',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.DEPENDS_ON,
  displayName: 'Blocked by',
  valueType: 'ENTITY',
  specificEntityType: 'TASK',
  isMultiSelect: true,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  value: [
    { entity_id: 'visible-task', entity_type: 'TASK' },
    { entity_id: 'hidden-task', entity_type: 'TASK' },
  ],
};
vi.mock('@queries/preview', () => ({
  useItemPreview: (entity: () => { id: string }) => {
    previews.reads(entity().id);
    return [() => previews.values.get(entity().id)];
  },
  isAccessiblePreviewItem: (value: PreviewItem | undefined) =>
    !!value && !value.loading && value.access === 'access',
}));
vi.mock('@property/hooks', () => ({
  useEntityProperties: () => ({ properties: () => [dependencyProperty] }),
  usePropertyEntityDisplay: vi.fn(),
}));
vi.mock('@queries/properties/entity', () => ({
  useBulkSaveEntityPropertiesMutation: () => ({ mutateAsync: save }),
}));
vi.mock('@queries/properties/graphql/task-dependency-source', () => ({
  createTaskDependencyQuery: () => ({
    data: {
      taskDependencies: {
        isBlocked: true,
        visibleBlockerIds: ['visible-task'],
        openBlockerIds: ['visible-task'],
        properties: [
          {
            propertyDefinitionId: '00000001-0000-0000-0000-000000000007',
            value: {
              __typename: 'GraphqlEntityReferencePropertyValue',
              references: [
                { entityId: 'visible-task' },
                { entityId: 'hidden-task' },
              ],
            },
          },
        ],
      },
    },
  }),
  createTaskDependencyStatesSource: () => ({ states: () => new Map() }),
}));
beforeEach(() => {
  previews.values.clear();
  previews.reads.mockClear();
  save.mockClear();
  openDocument.mockClear();
  previews.values.set('visible-task', {
    id: 'visible-task',
    type: 'document',
    access: 'access',
    loading: false,
    name: 'Prerequisite',
    rawName: 'Prerequisite',
    fileType: 'md',
    subType: { type: 'task', is_completed: false },
    documentMetadata: {
      canEdit: false,
      isBlocked: true,
      properties: [
        {
          propertyId: 'status',
          propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
          displayName: 'Status',
          valueType: 'SELECT_STRING',
          value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
          isMultiSelect: false,
          owner: { scope: 'system' },
          createdAt: new Date(0),
          updatedAt: new Date(0),
        },
      ],
    },
  });
  previews.values.set('hidden-task', {
    id: 'hidden-task',
    type: 'document',
    access: 'access',
    loading: false,
    name: 'Confidential prerequisite',
    rawName: 'Confidential prerequisite',
    fileType: 'md',
  });
});

const due = (value: Date | null): DateProperty => ({
  propertyId: 'due',
  propertyDefinitionId: '00000001-0000-0000-0000-000000000004',
  displayName: 'Due Date',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'DATE',
  value,
});

it('reads the range a dates pill shows, not the due date alone', () => {
  render(() => (
    <PropertyTooltip
      property={due(new Date(2026, 10, 24))}
      valueText="Nov 23 → Nov 24"
    />
  ));
  expect(screen.getByText('Nov 23 → Nov 24')).toBeTruthy();
  expect(screen.queryByText(/Nov 24, 2026/)).toBeNull();
});

it('reads a start-only pill rather than saying no due date is set', () => {
  render(() => <PropertyTooltip property={due(null)} valueText="Nov 23 →" />);
  expect(screen.getByText('Nov 23 →')).toBeTruthy();
  expect(screen.queryByText('No Due Date set')).toBeNull();
});

it('keeps the due date and the empty state without pill text', () => {
  render(() => <PropertyTooltip property={due(null)} />);
  expect(screen.getByText('No Due Date set')).toBeTruthy();
});

it('opens a readable task through shared navigation, including Shift-click, without reading hidden previews', () => {
  render(() => (
    <PropertyTooltip
      property={dependencyProperty}
      taskMembers={[
        { id: 'visible-task', visible: true },
        { id: 'hidden-task', visible: false },
      ]}
    />
  ));
  const button = screen.getByRole('button', { name: 'Prerequisite' });
  fireEvent.click(button);
  expect(openDocument).toHaveBeenLastCalledWith(
    'task',
    'visible-task',
    undefined,
    false
  );
  fireEvent.click(button, { shiftKey: true });
  expect(openDocument).toHaveBeenLastCalledWith(
    'task',
    'visible-task',
    undefined,
    true
  );
  const press = new MouseEvent('mousedown', {
    bubbles: true,
    cancelable: true,
  });
  button.dispatchEvent(press);
  expect(press.defaultPrevented).toBe(true);
  expect(screen.getAllByRole('button')).toHaveLength(1);
  expect(previews.reads).not.toHaveBeenCalledWith('hidden-task');
  expect(screen.queryByText('Confidential prerequisite')).toBeNull();
});

it('keeps an inaccessible task unnamed and non-navigating after preview denial', () => {
  previews.values.set('visible-task', {
    id: 'visible-task',
    type: 'document',
    access: 'no_access',
    loading: false,
  });
  render(() => (
    <PropertyTooltip
      property={{
        ...dependencyProperty,
        value: [dependencyProperty.value![0]],
      }}
    />
  ));
  expect(screen.queryByRole('button')).toBeNull();
  expect(screen.queryByText('Prerequisite')).toBeNull();
});

it('removes one blocker without opening its task or deleting another membership', async () => {
  render(() => <TaskStatusBlockers taskId="current-task" canEdit />);
  expect(screen.getByRole('button', { name: 'Prerequisite' })).toBeTruthy();
  fireEvent.click(screen.getAllByRole('button', { name: 'Remove blocker' })[0]);
  await Promise.resolve();
  expect(openDocument).not.toHaveBeenCalled();
  expect(save).toHaveBeenCalledExactlyOnceWith({
    properties: [
      {
        entityId: 'current-task',
        entityType: 'TASK',
        property: dependencyProperty,
        apiValues: {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'hidden-task', entity_type: 'TASK' }],
        },
      },
    ],
  });
  expect(previews.reads).not.toHaveBeenCalledWith('hidden-task');
});
