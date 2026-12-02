/**
 * @vitest-environment jsdom
 */

import {
  resolveTaskStatusId,
  TaskStatusIcon,
} from '@core/component/TaskStatusIcon';
import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
  useProperty,
} from '../core/context';
import { isOpenStatus } from '../core/task-dependencies';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '../identifiers';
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

afterEach(() => {
  cleanup();
  dependencies.ready = undefined;
  vi.useRealTimers();
});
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
const dependencies = vi.hoisted(() => ({
  empty: false,
  count: 1,
  models: 0,
  ready: undefined as (() => boolean) | undefined,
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
vi.mock('../queries/task-dependencies', async () => {
  const { onCleanup } = await import('solid-js');
  return {
    createTaskDependencyModel: (taskId: () => string) => {
      dependencies.models += 1;
      dependencies.taskId = taskId;
      onCleanup(() => {
        dependencies.models -= 1;
        if (dependencies.taskId === taskId) dependencies.taskId = undefined;
      });
      return {
        properties: () =>
          taskId() && (dependencies.ready?.() ?? true)
            ? [blockedBy, blocking]
            : [],
        state: () =>
          taskId() && (dependencies.ready?.() ?? true)
            ? { isBlocked: true }
            : undefined,
        blockers: () =>
          taskId() && (dependencies.ready?.() ?? true) && !dependencies.empty
            ? Array.from({ length: dependencies.count }, (_, index) => ({
                id: index === 0 ? 'prerequisite' : `prerequisite-${index}`,
                visible: true,
              }))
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
  };
});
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

vi.mock('../views/task-property-editor-view', () => ({
  TaskDependencyEditorView: () => {
    const ctx = useProperty();
    return (
      <output data-editor-for={ctx.property().propertyDefinitionId}>
        {String(ctx.editorOpen())}
      </output>
    );
  },
}));

it('opens only the Blocking editor on a view-only primary task', async () => {
  dependencies.empty = false;
  const user = userEvent.setup();
  const { container } = render(() => (
    <TaskDependencyPills
      taskId="current-task"
      properties={() => [blockedBy, blocking]}
      canEdit={false}
      onSave={async () => {}}
    />
  ));
  const editor = (id: string) =>
    container.querySelector(`[data-editor-for="${id}"]`);
  await user.click(screen.getByRole('link', { name: /Prerequisite/ }));
  expect(editor(SYSTEM_PROPERTY_IDS.DEPENDS_ON)?.textContent).toBe('false');
  await user.click(screen.getByRole('button', { name: 'Blocking' }));
  expect(editor(SYSTEM_PROPERTY_IDS.BLOCKING)?.textContent).toBe('true');
  expect(editor(SYSTEM_PROPERTY_IDS.DEPENDS_ON)?.textContent).toBe('false');
});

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
    await screen.findByText('Prerequisite', {
      selector: '[data-popper-positioner] button span',
    })
  ).closest('[data-popper-positioner]');
  expect(blockerCard).not.toBeNull();
  expect(blockerCard?.textContent).not.toContain('Dependent');
  expect(blockerCard?.textContent).not.toContain('current-task');
  await user.unhover(blockers);
  await user.hover(screen.getByRole('button', { name: 'Blocking' }));
  const dependentCard = (
    await screen.findByText('Dependent', {
      selector: '[data-popper-positioner] button span',
    })
  ).closest('[data-popper-positioner]');
  expect(dependentCard).not.toBeNull();
  expect(dependentCard?.textContent).not.toContain('Prerequisite');
  expect(dependentCard?.textContent).not.toContain('current-task');
});

it('defers badge dependency reads until hover and never opens an empty property card', async () => {
  dependencies.empty = true;
  const user = userEvent.setup();
  render(() => (
    <TaskDependencyHoverCard taskId="current-task">
      <span>Blocked status</span>
    </TaskDependencyHoverCard>
  ));
  expect(dependencies.taskId?.() ?? '').toBe('');
  await user.hover(screen.getByRole('link', { name: 'Blocked status' }));
  expect(dependencies.taskId?.() ?? '').toBe('');
  await waitFor(() => expect(dependencies.taskId?.()).toBe('current-task'));
  expect(screen.queryByText('Blocked by')).toBeNull();
  expect(screen.queryByText('No Blocked by set')).toBeNull();
});

it('composes status hover content without reading dependencies for unblocked or terminal statuses', async () => {
  dependencies.empty = false;
  vi.useFakeTimers();
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  const [blocked, setBlocked] = createSignal(false);
  const [statusId, setStatusId] = createSignal<string | undefined>(
    PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS
  );
  const [completed, setCompleted] = createSignal(false);
  render(() => (
    <TaskDependencyHoverCard
      taskId="current-task"
      disabled={
        !blocked() ||
        !isOpenStatus(resolveTaskStatusId(statusId(), completed()))
      }
      class="size-3"
    >
      <TaskStatusIcon
        statusId={statusId()}
        blocked={blocked()}
        completed={completed()}
        size="fill"
        badgeSize="sm"
      />
    </TaskDependencyHoverCard>
  ));
  const icon = screen.getByRole('img');
  await user.hover(icon);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.() ?? '').toBe('');
  await user.unhover(icon);
  expect(dependencies.models).toBe(0);
  setBlocked(true);
  expect(dependencies.models).toBe(1);
  expect(dependencies.taskId?.() ?? '').toBe('');
  await user.hover(icon);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.()).toBe('current-task');

  setStatusId(PROPERTY_OPTION_IDS.STATUS.COMPLETED);
  expect(dependencies.models).toBe(0);
  expect(dependencies.taskId?.() ?? '').toBe('');
  setStatusId(PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS);
  expect(dependencies.taskId?.() ?? '').toBe('');
  await user.unhover(icon);
  await user.hover(icon);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.()).toBe('current-task');
  setStatusId(PROPERTY_OPTION_IDS.STATUS.COMPLETED);
  expect(dependencies.taskId?.() ?? '').toBe('');
  expect(screen.queryByText('Prerequisite')).toBeNull();
  setStatusId(PROPERTY_OPTION_IDS.STATUS.CANCELED);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.() ?? '').toBe('');

  setStatusId('unknown-status');
  setCompleted(true);
  await user.unhover(icon);
  await user.hover(icon);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.() ?? '').toBe('');

  setStatusId(undefined);
  expect(dependencies.models).toBe(0);
  setStatusId(PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS);
  await user.unhover(icon);
  await user.hover(icon);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.()).toBe('current-task');
});
it('does not start badge reads when the pointer leaves before shared hover intent', async () => {
  vi.useFakeTimers();
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(() => (
    <TaskDependencyHoverCard taskId="current-task">
      <span>Quick pass</span>
    </TaskDependencyHoverCard>
  ));
  const trigger = screen.getByRole('link', { name: 'Quick pass' });
  await user.hover(trigger);
  await vi.advanceTimersByTimeAsync(249);
  expect(dependencies.taskId?.() ?? '').toBe('');
  await user.unhover(trigger);
  await vi.advanceTimersByTimeAsync(300);
  expect(dependencies.taskId?.() ?? '').toBe('');
  vi.useRealTimers();
});

it.each([2, 3, 4])(
  'keeps the %i-task pill summary usable without a single-title value',
  (count) => {
    dependencies.empty = false;
    dependencies.count = count;
    render(() => (
      <TaskDependencyPills
        taskId="current-task"
        direction="blockers"
        properties={() => [blockedBy]}
        canEdit={false}
        onSave={async () => {}}
      />
    ));
    expect(screen.getByText(`${count} tasks`)).toBeTruthy();
    dependencies.count = 1;
  }
);

it.each([false, true])(
  'admits arriving badge content only while hover intent remains active: leave=%s',
  async (leave) => {
    dependencies.empty = false;
    const [ready, setReady] = createSignal(false);
    dependencies.ready = ready;
    const user = userEvent.setup();
    render(() => (
      <TaskDependencyHoverCard taskId="current-task">
        <span>Pending badge</span>
      </TaskDependencyHoverCard>
    ));
    const trigger = screen.getByRole('link', { name: 'Pending badge' });
    await user.hover(trigger);
    await waitFor(() => expect(dependencies.taskId?.()).toBe('current-task'));
    expect(screen.queryByText('Prerequisite')).toBeNull();
    if (leave) await user.unhover(trigger);
    setReady(true);
    if (leave) {
      expect(screen.queryByText('Prerequisite')).toBeNull();
    } else {
      expect(
        await screen.findByRole('button', { name: 'Prerequisite' })
      ).toBeTruthy();
    }
  }
);
