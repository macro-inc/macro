/**
 * @vitest-environment jsdom
 */

import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
} from '../core/context';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { EntityProperty, Property } from '../types';
import { TaskDependencyHoverCard } from '../views/task-dependency-hover-card';
import { TaskDependencyPills } from '../views/task-dependency-pills';
import { PropertyPill } from './PropertyPill';
import { PropertyTooltip } from './PropertyTooltip';

const property: Property = {
  propertyId: 'status-property',
  propertyDefinitionId: 'status-definition',
  displayName: 'Status',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'SELECT_STRING',
  value: ['in-progress'],
};

function context(canEdit: boolean, value = property): PropertyRootContextValue {
  return {
    property: () => value,
    pickedEntityName: () => undefined,
    canEdit: () => canEdit,
    editorOpen: () => false,
    openEditor: vi.fn(),
    closeEditor: vi.fn(),
  };
}

afterEach(cleanup);
const dependencies = vi.hoisted(() => ({
  empty: false,
  taskId: undefined as (() => string) | undefined,
}));
const blockedBy: EntityProperty = {
  propertyId: 'blockers',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.DEPENDS_ON,
  displayName: 'Blocked by',
  valueType: 'ENTITY',
  specificEntityType: 'TASK',
  isMultiSelect: true,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  value: [{ entity_id: 'prerequisite', entity_type: 'TASK' }],
};
const blocking: EntityProperty = {
  ...blockedBy,
  propertyId: 'dependents',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.BLOCKING,
  displayName: 'Blocking',
  value: [{ entity_id: 'dependent', entity_type: 'TASK' }],
};
vi.mock('../queries/task-dependencies', () => ({
  createTaskDependencyModel: (taskId: () => string) => {
    dependencies.taskId = taskId;
    return {
      properties: () => (taskId() ? [blockedBy, blocking] : []),
      state: () => (taskId() ? { isBlocked: true } : undefined),
      blockers: () =>
        taskId() && !dependencies.empty
          ? [{ id: 'prerequisite', visible: true }]
          : [],
      blocking: () =>
        taskId() && !dependencies.empty
          ? [{ id: 'dependent', visible: true }]
          : [],
      statusId: () => undefined,
      pending: () => false,
      error: () => undefined,
    };
  },
}));
vi.mock('@queries/preview', () => ({
  useItemPreview: (entity: () => { id: string }) => [
    () => ({
      id: entity().id,
      type: 'document',
      access: 'access',
      loading: false,
      fileType: 'md',
      name: entity().id === 'prerequisite' ? 'Prerequisite' : 'Dependent',
    }),
  ],
  isAccessiblePreviewItem: (value: { access?: string } | undefined) =>
    value?.access === 'access',
}));

it('tabs straight to an editable pill, where Enter opens its editor', async () => {
  const user = userEvent.setup();
  const value = context(true);
  render(() => (
    <PropertyRootContext.Provider value={value}>
      <PropertyTooltip property={property}>
        <PropertyPill>Status</PropertyPill>
      </PropertyTooltip>
    </PropertyRootContext.Provider>
  ));

  await user.tab();
  expect(document.activeElement).toBe(screen.getByRole('button'));

  await user.keyboard('{Enter}');
  expect(value.openEditor).toHaveBeenCalledOnce();
});

it.each([
  { name: 'without edit access', canEdit: false, isMetadata: false },
  { name: 'on a metadata property', canEdit: true, isMetadata: true },
])(
  'keeps a tab stop on a value that may hold no control $name',
  async ({ canEdit, isMetadata }) => {
    const user = userEvent.setup();
    const value = { ...property, isMetadata };
    render(() => (
      <PropertyRootContext.Provider value={context(canEdit, value)}>
        <PropertyTooltip property={value}>
          <span>In progress</span>
        </PropertyTooltip>
      </PropertyRootContext.Provider>
    ));

    await user.tab();

    expect(document.activeElement).toBe(screen.getByRole('link'));
  }
);

it('keeps Blocked by and Blocking hovers on separate property values', async () => {
  dependencies.empty = false;
  const user = userEvent.setup();
  render(() => (
    <TaskDependencyPills
      taskId="current-task"
      properties={() => [blockedBy, blocking]}
      canEdit={false}
      onSave={async () => {}}
    />
  ));
  const blockers = screen.getByRole('link', { name: /Prerequisite/ });
  await user.hover(blockers);
  const blockerCard = (
    await screen.findByText('Prerequisite', { selector: 'a span' })
  ).closest('[data-popper-positioner]');
  expect(blockerCard).not.toBeNull();
  expect(blockerCard?.querySelector('a[href*="dependent"]')).toBeNull();
  expect(blockerCard?.querySelector('a[href*="current-task"]')).toBeNull();
  await user.unhover(blockers);
  await user.hover(screen.getByRole('button', { name: 'Blocking' }));
  const dependentCard = (
    await screen.findByText('Dependent', { selector: 'a span' })
  ).closest('[data-popper-positioner]');
  expect(dependentCard).not.toBeNull();
  expect(dependentCard?.querySelector('a[href*="prerequisite"]')).toBeNull();
  expect(dependentCard?.querySelector('a[href*="current-task"]')).toBeNull();
});

it('defers badge dependency reads until hover and never opens an empty property card', async () => {
  dependencies.empty = true;
  const user = userEvent.setup();
  render(() => (
    <TaskDependencyHoverCard taskId="current-task">
      <span>Blocked status</span>
    </TaskDependencyHoverCard>
  ));
  expect(dependencies.taskId?.()).toBe('');
  await user.hover(screen.getByRole('link', { name: 'Blocked status' }));
  expect(dependencies.taskId?.()).toBe('current-task');
  expect(screen.queryByText('Blocked by')).toBeNull();
  expect(screen.queryByText('No Blocked by set')).toBeNull();
});
