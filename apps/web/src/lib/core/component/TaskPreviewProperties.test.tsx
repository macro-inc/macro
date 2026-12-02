import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import type { PreviewDocumentProperties } from '@queries/preview/types';
import { render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// Test preview composition/data ownership independently of the property editors.
vi.mock('@property', () => ({
  Property: {
    Root: (props: {
      canEdit: boolean;
      property: Property;
      children: (property: () => Property) => import('solid-js').JSX.Element;
    }) => (
      <div data-status-editable={String(props.canEdit)}>
        {props.children(() => props.property)}
      </div>
    ),
    Tooltip: (props: { children: import('solid-js').JSX.Element }) =>
      props.children,
    EditTrigger: (
      props: import('solid-js').JSX.ButtonHTMLAttributes<HTMLButtonElement>
    ) => <button {...props} />,
    Icon: (props: { property: Property }) => (
      <span>icon:{String(props.property.value)}</span>
    ),
    Text: (props: { property: Property }) => (
      <span>{String(props.property.value)}</span>
    ),
    PopoverEditor: () => null,
  },
}));

const propertiesQuery = vi.hoisted(() => vi.fn());
const accessQuery = vi.hoisted(() => vi.fn());
vi.mock('@property/hooks', () => ({ useEntityProperties: propertiesQuery }));
vi.mock('@queries/storage/document-metadata', () => ({
  useDocumentAccessLevelQuery: accessQuery,
}));
vi.mock('@queries/properties/entity', () => ({
  useBulkSaveEntityPropertiesMutation: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('@core/component/UserIcon', () => ({
  UserIcon: () => <span>avatar</span>,
}));
vi.mock('@property/component/propertyValue/PropertyValueIcon', () => ({
  PropertyValueIcon: (props: { optionId: string }) => (
    <span>{props.optionId}</span>
  ),
}));
vi.mock('@block-md/component/InlinePropertyValue', () => ({
  InlinePropertyValue: (props: { property: Property }) => (
    <span>{props.property.displayName}</span>
  ),
}));
vi.mock('@core/component/SharePermissions', () => ({
  getPermissions: (value: unknown) => value,
  hasPermissions: () => false,
  Permissions: { CAN_EDIT: 1 },
}));
vi.mock('@property/component/modal', () => ({ Modals: () => null }));
vi.mock('@property/context/PropertiesContext', () => ({
  PropertiesProvider: (props: {
    canEdit: boolean;
    children: import('solid-js').JSX.Element;
  }) => (
    <section data-can-edit={String(props.canEdit)}>{props.children}</section>
  ),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({
    replaceOrInsertSplit: vi.fn(),
    insertSplit: vi.fn(),
  }),
}));
vi.mock('@queries/preview', async () => ({
  ...(await import('@queries/preview/types')),
  enqueuePreviewWakeup: vi.fn(),
  useItemPreview: vi.fn(),
}));
vi.mock('./DocumentPreview', () => ({ PopupPreview: () => null }));
vi.mock('@core/constant/allBlocks', () => ({
  fileTypeToBlockName: (type: string) => type,
}));
vi.mock('@property/views/task-dependency-hover-card', () => ({
  TaskDependencyHoverCard: (
    props: import('solid-js').ParentProps<{ class?: string }>
  ) => <span class={props.class}>{props.children}</span>,
}));

import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { InlineTaskProperties } from './InlineTaskProperties';
import { useItemPreviewData } from './ItemPreview';
import {
  TaskPropertiesPreview,
  TaskPropertiesPreviewProvider,
} from './TaskPropertiesPreview';
import { resolveTaskStatusId, TaskStatusIcon } from './TaskStatusIcon';

beforeEach(() => {
  vi.clearAllMocks();
  propertiesQuery.mockReturnValue({
    properties: () => [],
    isLoading: () => false,
    refetch: vi.fn(),
  });
  accessQuery.mockReturnValue({ isSuccess: true, data: 'view' });
});

const status = {
  propertyId: 'assignment',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
  displayName: 'Status',
  valueType: 'SELECT_STRING',
  value: ['status-1'],
  isMultiSelect: false,
} as Property;

describe('task preview data ownership', () => {
  it('shares one REST property and permission subscription across both slots', () => {
    const [properties, setProperties] = createSignal<Property[]>([status]);
    propertiesQuery.mockReturnValue({
      properties,
      isLoading: () => false,
      refetch: vi.fn(),
    });
    const view = render(() => (
      <TaskPropertiesPreviewProvider taskId="task">
        <TaskPropertiesPreview taskId="task" mode="status" />
        <TaskPropertiesPreview taskId="task" mode="details" />
      </TaskPropertiesPreviewProvider>
    ));
    expect(propertiesQuery).toHaveBeenCalledTimes(1);
    expect(accessQuery).toHaveBeenCalledTimes(1);
    expect(
      view.getByRole('button', { name: /Task status: status-1/ })
    ).toBeTruthy();
    setProperties([
      { ...status, value: ['status-2'] } as Property,
      {
        ...status,
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
        displayName: 'Priority',
      } as Property,
    ]);
    expect(
      view.getByRole('button', { name: /Task status: status-2/ })
    ).toBeTruthy();
    expect(view.container.textContent).toContain('Priority');
    expect(propertiesQuery).toHaveBeenCalledTimes(1);
    expect(accessQuery).toHaveBeenCalledTimes(1);
    view.unmount();
  });

  it('shares pending and loaded GraphQL data without mounting REST subscriptions', () => {
    const [metadata, setMetadata] = createSignal<PreviewDocumentProperties>({
      properties: undefined,
      canEdit: false,
      refetch: vi.fn(async () => {}),
    });
    const view = render(() => (
      <TaskPropertiesPreviewProvider
        taskId="task"
        previewProperties={metadata()}
      >
        <TaskPropertiesPreview taskId="task" mode="status" />
        <TaskPropertiesPreview taskId="task" mode="details" />
      </TaskPropertiesPreviewProvider>
    ));
    expect(propertiesQuery).not.toHaveBeenCalled();
    expect(accessQuery).not.toHaveBeenCalled();
    setMetadata((old) => ({ ...old, properties: [status], canEdit: true }));
    expect(
      view
        .getByRole('button', { name: /Task status: status-1/ })
        .getAttribute('aria-disabled')
    ).toBe('false');
    setMetadata((old) => ({ ...old, canEdit: false }));
    expect(
      view
        .getByRole('button', { name: /Task status: status-1/ })
        .getAttribute('aria-disabled')
    ).toBe('true');
    expect(propertiesQuery).not.toHaveBeenCalled();
    expect(accessQuery).not.toHaveBeenCalled();
    view.unmount();
  });

  it('does not subscribe for non-task card content', () => {
    const view = render(() => (
      <TaskPropertiesPreviewProvider>
        <span>Document</span>
      </TaskPropertiesPreviewProvider>
    ));
    expect(view.container.textContent).toBe('Document');
    expect(propertiesQuery).not.toHaveBeenCalled();
    expect(accessQuery).not.toHaveBeenCalled();
    view.unmount();
  });

  it('renders an icon-only status control that tracks values and permissions', () => {
    const [metadata, setMetadata] = createSignal<PreviewDocumentProperties>({
      properties: [status],
      canEdit: true,
      refetch: vi.fn(async () => {}),
    });
    const view = render(() => (
      <TaskPropertiesPreview
        taskId="task"
        mode="status"
        previewProperties={metadata()}
      />
    ));
    expect(
      view
        .getByRole('button', { name: /Task status: status-1/ })
        .getAttribute('aria-disabled')
    ).toBe('false');
    expect(view.container.textContent).toContain('icon:status-1');
    setMetadata((old) => ({
      ...old,
      canEdit: false,
      properties: [{ ...status, value: ['status-2'] } as Property],
    }));
    expect(
      view
        .getByRole('button', { name: /Task status: status-2/ })
        .getAttribute('aria-disabled')
    ).toBe('true');
    expect(
      view.container
        .querySelector('[data-status-editable]')
        ?.getAttribute('data-status-editable')
    ).toBe('false');
    expect(propertiesQuery).not.toHaveBeenCalled();
    expect(accessQuery).not.toHaveBeenCalled();
    view.unmount();
  });

  it('keeps the focused status control and detail chips through a fresh emission', () => {
    const priority = {
      ...status,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      displayName: 'Priority',
    } as Property;
    const [properties, setProperties] = createSignal<Property[]>([
      status,
      priority,
    ]);
    propertiesQuery.mockReturnValue({
      properties,
      isLoading: () => false,
      refetch: vi.fn(),
    });
    const view = render(() => (
      <TaskPropertiesPreviewProvider taskId="task">
        <TaskPropertiesPreview taskId="task" mode="status" />
        <TaskPropertiesPreview taskId="task" mode="details" />
      </TaskPropertiesPreviewProvider>
    ));
    const statusControl = view.getByRole('button', {
      name: /Task status: status-1/,
    });
    const detailChip = view.getByText('Priority');
    statusControl.focus();

    setProperties([
      { ...status, value: ['status-2'] } as Property,
      { ...priority },
    ]);

    expect(document.activeElement).toBe(statusControl);
    expect(statusControl.textContent).toContain('status-2');
    expect(detailChip.isConnected).toBe(true);
    view.unmount();
  });

  it('omits the duplicate status chip from card details', () => {
    const priority = {
      ...status,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      displayName: 'Priority',
    } as Property;
    const view = render(() => (
      <TaskPropertiesPreview
        taskId="task"
        mode="details"
        previewProperties={{
          properties: [status, priority],
          canEdit: true,
          refetch: vi.fn(async () => {}),
        }}
      />
    ));
    expect(view.container.textContent).toBe('Priority');
    view.unmount();
  });

  it('never mounts child queries for pending or loaded GraphQL edges', () => {
    const priority = {
      ...status,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      displayName: 'Priority',
      value: ['priority-1'],
    } as Property;
    const [metadata, setMetadata] = createSignal<PreviewDocumentProperties>({
      properties: undefined,
      canEdit: false,
      refetch: vi.fn(async () => {}),
    });
    const view = render(() => (
      <>
        <InlineTaskProperties taskId="task" previewProperties={metadata()} />
        <TaskPropertiesPreview taskId="task" previewProperties={metadata()} />
      </>
    ));
    try {
      expect(propertiesQuery).not.toHaveBeenCalled();
      expect(accessQuery).not.toHaveBeenCalled();
      setMetadata((old) => ({ ...old, properties: [], canEdit: false }));
      expect(view.container.textContent).toBe('');
      setMetadata((old) => ({
        ...old,
        properties: [status, priority],
        canEdit: true,
      }));
      expect(view.container.textContent).toContain('priority-1');
      // The mention's leading icon already shows status.
      expect(view.container.textContent).not.toContain('status-1');
      expect(view.container.querySelector('section')?.dataset.canEdit).toBe(
        'true'
      );
      // A live property write and permission change flow through without a refetch.
      setMetadata((old) => ({
        ...old,
        properties: [
          status,
          { ...priority, value: ['priority-2'] } as Property,
        ],
        canEdit: false,
      }));
      expect(view.container.textContent).toContain('priority-2');
      expect(view.container.textContent).not.toContain('priority-1');
      expect(view.container.querySelector('section')?.dataset.canEdit).toBe(
        'false'
      );
      expect(propertiesQuery).not.toHaveBeenCalled();
      expect(accessQuery).not.toHaveBeenCalled();
    } finally {
      view.unmount();
    }
  });

  it('retains standalone/REST fallback queries', () => {
    const view = render(() => (
      <>
        <InlineTaskProperties taskId="task" />
        <TaskPropertiesPreview taskId="task" />
      </>
    ));
    try {
      expect(propertiesQuery).toHaveBeenCalledTimes(2);
      expect(accessQuery).toHaveBeenCalledTimes(1);
    } finally {
      view.unmount();
    }
  });
  it.each([
    { className: 'text-accent mr-2', theme: undefined, color: 'text-accent' },
    {
      className: undefined,
      theme: undefined,
      color: 'text-task-status-in-progress',
    },
    { className: 'mr-2', theme: 'monochrome' as const, color: 'text-current' },
  ])(
    'preserves task preview color $color without duplicating footprint classes',
    ({ className, theme, color }) => {
      function PreviewIcon() {
        const preview = useItemPreviewData(
          () => ({ id: 'task', type: 'document' }),
          () => ({
            id: 'task',
            type: 'document',
            access: 'access',
            loading: false,
            name: 'Task',
            rawName: 'Task',
            subType: { type: 'task', is_completed: false },
            documentMetadata: {
              canEdit: false,
              isBlocked: false,
              properties: [
                {
                  ...status,
                  valueType: 'SELECT_STRING',
                  value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
                },
              ],
            },
          })
        );
        return (
          <preview.ItemEntityIcon class={className} theme={theme} size="md" />
        );
      }
      const view = render(() => <PreviewIcon />);
      try {
        const iconRoot = view.getByRole('img').parentElement;
        expect(iconRoot?.classList.contains('text-current')).toBe(true);
        expect(iconRoot?.parentElement?.classList.contains(color)).toBe(true);
        expect(iconRoot?.classList.contains('mr-2')).toBe(false);
        expect(view.container.querySelectorAll('.mr-2')).toHaveLength(
          className ? 1 : 0
        );
      } finally {
        view.unmount();
      }
    }
  );

  it.each([
    { badgeSize: 'xs' as const, box: 8, mark: 6 },
    { badgeSize: 'sm' as const, box: 9, mark: 7 },
    { badgeSize: 'md' as const, box: 11, mark: 8 },
  ])(
    'keeps $badgeSize badge size and caller icon class independent of the glyph',
    ({ badgeSize, box, mark }) => {
      const view = render(() => (
        <span class="size-4 text-current">
          <TaskStatusIcon
            statusId={PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS}
            blocked
            size="fill"
            badgeSize={badgeSize}
            class="text-current"
          />
        </span>
      ));
      const icon = view.getByRole('img');
      expect(icon.parentElement?.classList.contains('text-current')).toBe(true);
      expect(icon.parentElement?.classList.contains('w-full')).toBe(true);
      expect(icon.querySelector('svg')?.classList.contains('size-full')).toBe(
        true
      );
      const badge = icon.querySelector('svg + span');
      expect(badge?.getAttribute('style')).toContain(`width: ${box}px`);
      expect(badge?.querySelector('svg')?.getAttribute('style')).toContain(
        `width: ${mark}px`
      );
      view.unmount();
    }
  );

  it('resolves hover eligibility against the same status as the icon', () => {
    expect(resolveTaskStatusId('unknown', true)).toBe(
      PROPERTY_OPTION_IDS.STATUS.COMPLETED
    );
    expect(
      resolveTaskStatusId(PROPERTY_OPTION_IDS.STATUS.IN_REVIEW, true)
    ).toBe(PROPERTY_OPTION_IDS.STATUS.IN_REVIEW);
  });

  it('follows recognized status through terminal and reopened updates before completion hints', () => {
    const [statusId, setStatusId] = createSignal<string | undefined>(
      PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS
    );
    const [completed, setCompleted] = createSignal(true);
    const view = render(() => (
      <TaskStatusIcon
        statusId={statusId()}
        completed={completed()}
        blocked
        size="xs"
        badgeSize="md"
      />
    ));
    try {
      const icon = view.getByRole('img');
      expect(icon.getAttribute('aria-label')).toBe(
        'Task: In progress, Blocked'
      );
      expect(icon.querySelectorAll('svg')).toHaveLength(2);

      setStatusId(PROPERTY_OPTION_IDS.STATUS.COMPLETED);
      expect(icon.getAttribute('aria-label')).toBe('Task: Completed');
      expect(icon.querySelectorAll('svg')).toHaveLength(1);

      setStatusId(PROPERTY_OPTION_IDS.STATUS.CANCELED);
      expect(icon.getAttribute('aria-label')).toBe('Task: Canceled');
      expect(icon.querySelectorAll('svg')).toHaveLength(1);

      setStatusId(PROPERTY_OPTION_IDS.STATUS.IN_REVIEW);
      expect(icon.getAttribute('aria-label')).toBe('Task: In review, Blocked');
      expect(icon.querySelectorAll('svg')).toHaveLength(2);

      setStatusId('unknown-status');
      expect(icon.getAttribute('aria-label')).toBe('Task: Completed');
      expect(icon.querySelectorAll('svg')).toHaveLength(1);

      setStatusId(undefined);
      setCompleted(false);
      expect(icon.getAttribute('aria-label')).toBe(
        'Task: Not started, Blocked'
      );
      expect(icon.querySelectorAll('svg')).toHaveLength(2);
    } finally {
      view.unmount();
    }
  });
});
