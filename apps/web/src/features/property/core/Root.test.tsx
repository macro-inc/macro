import { fireAndForget } from '@core/util/fireAndForget';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { afterEach, expect, it, vi } from 'vitest';
import { InlineBooleanEditor } from '../editors/inline/InlineBooleanEditor';
import { InlineNumberEditor } from '../editors/inline/InlineNumberEditor';
import { InlineTextEditor } from '../editors/inline/InlineTextEditor';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type {
  BooleanProperty,
  DateApiValue,
  DateProperty,
  EntityProperty,
  NumberProperty,
  SelectProperty,
  StringProperty,
} from '../types';
import { formatDateValue } from '../utils/formatting';
import { getSelectValues } from '../utils/typeGuards';
import { useProperty } from './context';
import { Root } from './Root';
import {
  createValueEditorRequests,
  ValueEditorRequestContext,
} from './value-editor-request';

vi.mock('@core/component/HoverCard', () => ({
  useHoldParentHoverCardOpen: () => {},
}));

const priority: SelectProperty = {
  propertyId: 'priority-assignment',
  propertyDefinitionId: 'priority-definition',
  displayName: 'Priority',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'SELECT_STRING',
  value: ['low'],
};

function Pick(props: { option: string }) {
  const ctx = useProperty();
  const pick = async () => {
    try {
      await ctx.onSave?.(ctx.property(), {
        valueType: 'SELECT_STRING',
        values: [props.option],
      });
    } catch {
      // Each test settles its saves.
    }
  };
  return (
    <button onClick={() => fireAndForget(pick(), 'property-root-test')}>
      Pick {props.option}
    </button>
  );
}

function setup() {
  const [source, setSource] = createSignal<SelectProperty>(priority);
  const saves: PromiseWithResolvers<void>[] = [];
  const onSave = vi.fn(() => {
    const save = Promise.withResolvers<void>();
    saves.push(save);
    return save.promise;
  });
  render(() => (
    <Root property={source()} canEdit onSave={onSave}>
      {(shown) => (
        <>
          <output>{getSelectValues(shown()).join(',')}</output>
          <Pick option="high" />
          <Pick option="urgent" />
        </>
      )}
    </Root>
  ));
  const shown = () => screen.getByRole('status').textContent;
  return { saves, onSave, setSource, shown };
}

afterEach(cleanup);

it('shows a pick while it saves and until the source moves past it', async () => {
  const { saves, onSave, setSource, shown } = setup();

  fireEvent.click(screen.getByText('Pick high'));
  expect(shown()).toBe('high');
  expect(onSave).toHaveBeenCalledExactlyOnceWith(priority, {
    valueType: 'SELECT_STRING',
    values: ['high'],
  });

  // An unrelated emission before the save settles keeps the pick.
  setSource({ ...priority });
  expect(shown()).toBe('high');

  saves[0].resolve();
  await saves[0].promise;
  expect(shown()).toBe('high');

  setSource({ ...priority, value: ['high'] });
  expect(shown()).toBe('high');
  setSource({ ...priority, value: ['medium'] });
  expect(shown()).toBe('medium');
});

it('drops a failed pick without clearing a newer one', async () => {
  const { saves, shown } = setup();

  fireEvent.click(screen.getByText('Pick high'));
  fireEvent.click(screen.getByText('Pick urgent'));
  expect(shown()).toBe('urgent');

  saves[0].reject(new Error('rejected'));
  await expect(saves[0].promise).rejects.toThrow('rejected');
  expect(shown()).toBe('urgent');

  saves[1].reject(new Error('rejected'));
  await expect(saves[1].promise).rejects.toThrow('rejected');
  expect(shown()).toBe('low');
});

it('keeps a saving pick through ID assignment but not on another property', () => {
  const { setSource, shown } = setup();

  fireEvent.click(screen.getByText('Pick high'));
  setSource({ ...priority, propertyId: 'assigned-after-save' });
  expect(shown()).toBe('high');

  setSource({
    ...priority,
    propertyId: 'status-assignment',
    propertyDefinitionId: 'status-definition',
    value: ['todo'],
  });
  expect(shown()).toBe('todo');
});

const project: EntityProperty = {
  propertyId: 'project-assignment',
  propertyDefinitionId: 'project-definition',
  displayName: 'Project',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  specificEntityType: 'INITIATIVE',
  value: [{ entity_id: 'launch', entity_type: 'INITIATIVE' }],
};

function PickProject() {
  const ctx = useProperty();
  const pick = async () => {
    try {
      await ctx.onSave?.(
        ctx.property(),
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'redesign', entity_type: 'INITIATIVE' }],
        },
        new Map([['redesign', 'Website redesign']])
      );
    } catch {
      // Each test settles its saves.
    }
  };
  return (
    <>
      <output>{ctx.pickedEntityName('redesign')}</output>
      <button onClick={() => fireAndForget(pick(), 'property-root-test')}>
        Pick redesign
      </button>
    </>
  );
}

it('names a picked entity until its own read can answer, on its property only', async () => {
  const [source, setSource] = createSignal<EntityProperty>(project);
  const saves: PromiseWithResolvers<void>[] = [];
  const onSave = vi.fn(() => {
    const save = Promise.withResolvers<void>();
    saves.push(save);
    return save.promise;
  });
  render(() => (
    <Root property={source()} canEdit onSave={onSave}>
      <PickProject />
    </Root>
  ));
  const pickedName = () => screen.getByRole('status').textContent;

  fireEvent.click(screen.getByText('Pick redesign'));
  expect(pickedName()).toBe('Website redesign');
  expect(onSave).toHaveBeenCalledExactlyOnceWith(project, {
    valueType: 'ENTITY',
    refs: [{ entity_id: 'redesign', entity_type: 'INITIATIVE' }],
  });

  saves[0].resolve();
  await saves[0].promise;
  // The source can show the pick before the chip's own read answers.
  setSource({
    ...project,
    value: [{ entity_id: 'redesign', entity_type: 'INITIATIVE' }],
  });
  expect(pickedName()).toBe('Website redesign');

  setSource({
    ...project,
    propertyId: 'status-assignment',
    propertyDefinitionId: 'status-definition',
  });
  expect(pickedName()).toBe('');
});

it('drops the picked names when their save fails', async () => {
  const save = Promise.withResolvers<void>();
  render(() => (
    <Root property={project} canEdit onSave={() => save.promise}>
      <PickProject />
    </Root>
  ));

  fireEvent.click(screen.getByText('Pick redesign'));
  expect(screen.getByRole('status').textContent).toBe('Website redesign');

  save.reject(new Error('rejected'));
  await expect(save.promise).rejects.toThrow('rejected');
  expect(screen.getByRole('status').textContent).toBe('');
});

function EditorToggle() {
  const ctx = useProperty();
  return (
    <>
      <button onClick={(event) => ctx.openEditor(event.currentTarget)}>
        Edit
      </button>
      <input aria-label="Search" />
      <button onClick={() => ctx.closeEditor()}>Close</button>
      <button onClick={() => ctx.restoreFocus()}>Restore focus</button>
    </>
  );
}

function renderEditor() {
  render(() => (
    <>
      <input aria-label="Title" />
      <Root property={priority} canEdit>
        <EditorToggle />
      </Root>
    </>
  ));
  return {
    title: screen.getByLabelText('Title'),
    search: screen.getByLabelText('Search'),
    pill: screen.getByText('Edit'),
  };
}

const nextTask = () => new Promise((resolve) => setTimeout(resolve));

it('returns focus to the pill after the editor took it', async () => {
  const { search, pill } = renderEditor();

  pill.focus();
  fireEvent.click(pill);
  search.focus();
  fireEvent.click(screen.getByText('Close'));
  await nextTask();

  expect(document.activeElement).toBe(pill);
});

it('returns focus to the pill once a dialog the closed editor opened lets it go', async () => {
  const { search, pill } = renderEditor();

  pill.focus();
  fireEvent.click(pill);
  search.focus();
  fireEvent.click(screen.getByText('Close'));
  await nextTask();
  // A dialog takes focus, then leaves the page with none as it closes.
  search.focus();
  search.blur();
  expect(document.activeElement).toBe(document.body);

  fireEvent.click(screen.getByText('Restore focus'));
  await nextTask();

  expect(document.activeElement).toBe(pill);
});

it('returns focus to its own root when another shows the same property', async () => {
  const [replaced, setReplaced] = createSignal(false);
  const Pill = () => {
    const ctx = useProperty();
    return (
      <Show
        when={replaced()}
        fallback={
          <button onClick={(event) => ctx.openEditor(event.currentTarget)}>
            Set
          </button>
        }
      >
        <button>Saved</button>
      </Show>
    );
  };
  const Close = () => {
    const ctx = useProperty();
    return <button onClick={() => ctx.closeEditor()}>Close</button>;
  };
  render(() => (
    <>
      <Root property={priority}>
        <button>Title row pill</button>
      </Root>
      <Root property={priority}>
        <Pill />
        <Close />
      </Root>
    </>
  ));

  fireEvent.click(screen.getByText('Set'));
  setReplaced(true);
  fireEvent.click(screen.getByText('Close'));
  await nextTask();

  expect(document.activeElement).toBe(screen.getByText('Saved'));
});

it('leaves focus in the field the editor found it in', async () => {
  const { title, pill } = renderEditor();

  // A touch pill opens without taking focus from the title.
  title.focus();
  fireEvent.click(pill);
  fireEvent.click(screen.getByText('Close'));
  await nextTask();

  expect(document.activeElement).toBe(title);
});

it('edits an empty-value slot and preserves zero as a number', async () => {
  const field: NumberProperty = {
    ...priority,
    propertyDefinitionId: 'number-definition',
    displayName: 'Estimate',
    valueType: 'NUMBER',
    value: null,
  };
  const saved = Promise.withResolvers<void>();
  const onSave = vi.fn(() => saved.promise);
  render(() => (
    <Root property={field} canEdit onSave={onSave}>
      <InlineNumberEditor emptyValue={<span>Not set</span>} />
    </Root>
  ));

  fireEvent.click(screen.getByRole('button', { name: 'Not set' }));
  const input = screen.getByRole('spinbutton');
  fireEvent.input(input, { target: { value: '0' } });
  fireEvent.keyDown(input, { key: 'Enter' });
  expect(onSave).toHaveBeenCalledExactlyOnceWith(field, {
    valueType: 'NUMBER',
    value: 0,
  });
  saved.resolve();
  await saved.promise;
  expect(await screen.findByRole('button', { name: '0' })).toBeTruthy();
});

it('focuses a just-added checkbox instead of toggling it', async () => {
  const field: BooleanProperty = {
    ...priority,
    propertyDefinitionId: 'archived-definition',
    displayName: 'Archived',
    valueType: 'BOOLEAN',
    value: null,
  };
  const onSave = vi.fn(async () => {});
  render(() => {
    const requests = createValueEditorRequests();
    requests.request(field.propertyDefinitionId);
    return (
      <ValueEditorRequestContext.Provider value={requests}>
        <Root property={field} canEdit onSave={onSave}>
          <InlineBooleanEditor />
        </Root>
      </ValueEditorRequestContext.Provider>
    );
  });

  const toggle = screen.getByRole('button');
  await vi.waitFor(() => expect(document.activeElement).toBe(toggle));
  expect(onSave).not.toHaveBeenCalled();
});

it('keeps empty-value slots passive for read-only inline fields', () => {
  const field: StringProperty = {
    ...priority,
    propertyDefinitionId: 'text-definition',
    displayName: 'Description',
    valueType: 'STRING',
    value: null,
  };
  const onSave = vi.fn();
  render(() => (
    <Root property={field} canEdit={false} onSave={onSave}>
      <InlineTextEditor emptyValue={<span>Not set</span>} />
    </Root>
  ));

  fireEvent.click(screen.getByRole('button', { name: 'Not set' }));
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(onSave).not.toHaveBeenCalled();
});

it('shows a pick of remaining references unchanged while the source rewrites its list in place', async () => {
  const [query, setQuery] = createStore<{ property: EntityProperty }>({
    property: {
      propertyId: 'related-assignment',
      propertyDefinitionId: 'related-definition',
      displayName: 'Related',
      isMultiSelect: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      valueType: 'ENTITY',
      value: [
        { entity_id: 'acme', entity_type: 'COMPANY' },
        { entity_id: 'task', entity_type: 'TASK' },
        { entity_id: 'doc', entity_type: 'DOCUMENT' },
      ],
    },
  });
  function RemoveFirst() {
    const ctx = useProperty();
    const shown = () => ctx.property() as EntityProperty;
    const remove = async () => {
      await ctx.onSave?.(shown(), {
        valueType: 'ENTITY',
        refs: (shown().value ?? []).slice(1),
      });
    };
    return (
      <button onClick={() => fireAndForget(remove(), 'property-root-test')}>
        {(shown().value ?? []).map((ref) => ref.entity_id).join(',')}
      </button>
    );
  }
  render(() => (
    <Root
      property={query.property}
      canEdit
      onSave={() => new Promise<void>(() => {})}
    >
      <RemoveFirst />
    </Root>
  ));

  await fireEvent.click(screen.getByRole('button', { name: 'acme,task,doc' }));
  setQuery(
    'property',
    'value',
    reconcile([
      { entity_id: 'task', entity_type: 'TASK' as const },
      { entity_id: 'doc', entity_type: 'DOCUMENT' as const },
    ])
  );

  expect(screen.getByRole('button').textContent).toBe('task,doc');
});

it('drops a saved pick once a store source changes in place', async () => {
  const [query, setQuery] = createStore<{ property: EntityProperty }>({
    property: {
      propertyId: 'related-assignment',
      propertyDefinitionId: 'related-definition',
      displayName: 'Related',
      isMultiSelect: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      valueType: 'ENTITY',
      value: [
        { entity_id: 'acme', entity_type: 'COMPANY' },
        { entity_id: 'task', entity_type: 'TASK' },
      ],
    },
  });
  function RemoveFirst() {
    const ctx = useProperty();
    const shown = () => ctx.property() as EntityProperty;
    const remove = async () => {
      await ctx.onSave?.(shown(), {
        valueType: 'ENTITY',
        refs: (shown().value ?? []).slice(1),
      });
    };
    return (
      <button onClick={() => fireAndForget(remove(), 'property-root-test')}>
        {(shown().value ?? []).map((ref) => ref.entity_id).join(',')}
      </button>
    );
  }
  const saved = Promise.withResolvers<void>();
  render(() => (
    <Root property={query.property} canEdit onSave={() => saved.promise}>
      <RemoveFirst />
    </Root>
  ));

  await fireEvent.click(screen.getByRole('button', { name: 'acme,task' }));
  setQuery(
    'property',
    'value',
    reconcile([{ entity_id: 'task', entity_type: 'TASK' as const }])
  );
  saved.resolve();
  await saved.promise;
  await Promise.resolve();
  expect(screen.getByRole('button').textContent).toBe('task');

  // Someone else adds a reference: the same property object, a new value.
  setQuery(
    'property',
    'value',
    reconcile([
      { entity_id: 'task', entity_type: 'TASK' as const },
      { entity_id: 'doc', entity_type: 'DOCUMENT' as const },
    ])
  );

  expect(screen.getByRole('button').textContent).toBe('task,doc');
});

it('rolls back a failed multi-task dependency pick and forgets its picked names', async () => {
  const dependency: EntityProperty = {
    ...priority,
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.BLOCKING,
    displayName: 'Blocking',
    valueType: 'ENTITY',
    isMultiSelect: true,
    specificEntityType: 'TASK',
    value: [{ entity_id: 'original', entity_type: 'TASK' }],
  };
  const rejected = Promise.withResolvers<void>();
  function PickDependencies() {
    const ctx = useProperty();
    const ids = () => {
      const current = ctx.property();
      return current.valueType === 'ENTITY'
        ? current.value?.map((ref) => ref.entity_id).join(',')
        : '';
    };
    const pick = async () => {
      try {
        await ctx.onSave?.(
          ctx.property(),
          {
            valueType: 'ENTITY',
            refs: [
              { entity_id: 'editable', entity_type: 'TASK' },
              { entity_id: 'view-only', entity_type: 'TASK' },
            ],
          },
          new Map([['view-only', 'Read-only task']])
        );
      } catch {
        // The mutation owns the failure message.
      }
    };
    return (
      <>
        <output>{ids()}</output>
        <span>{ctx.pickedEntityName('view-only')}</span>
        <button onClick={() => fireAndForget(pick(), 'property-test')}>
          Pick dependencies
        </button>
      </>
    );
  }
  render(() => (
    <Root property={dependency} canEdit onSave={() => rejected.promise}>
      <PickDependencies />
    </Root>
  ));
  fireEvent.click(screen.getByText('Pick dependencies'));
  expect(screen.getByRole('status').textContent).toBe('editable,view-only');
  expect(screen.getByText('Read-only task')).toBeTruthy();
  rejected.reject(new Error('Access denied'));
  await expect(rejected.promise).rejects.toThrow('Access denied');
  await Promise.resolve();
  expect(screen.getByRole('status').textContent).toBe('original');
  expect(screen.queryByText('Read-only task')).toBeNull();
});

const due: DateProperty = {
  propertyId: 'due-assignment',
  propertyDefinitionId: 'due-definition',
  displayName: 'Due Date',
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'DATE',
  value: new Date('2026-12-06T03:00:00Z'),
  hasTime: true,
};

function PickDate(props: { label: string; value: DateApiValue }) {
  const ctx = useProperty();
  const pick = async () => {
    await ctx.onSave?.(ctx.property(), props.value);
  };
  return (
    <button onClick={() => fireAndForget(pick(), 'property-root-test')}>
      {props.label}
    </button>
  );
}

/** Shows a date property's pill text through a save that never lands. */
function renderHeldDate(source: DateProperty, pick: DateApiValue) {
  render(() => (
    <Root
      property={source}
      canEdit
      onSave={() => Promise.withResolvers<void>().promise}
    >
      {(shown) => {
        const date = () => shown() as DateProperty;
        return (
          <>
            <output>
              {formatDateValue(date().value!, date().hasTime, true)}
            </output>
            <PickDate label="Pick" value={pick} />
          </>
        );
      }}
    </Root>
  ));
  fireEvent.click(screen.getByText('Pick'));
  return screen.getByRole('status').textContent;
}

it('shows a whole day picked from a timed date while it saves', () => {
  const wholeDay = new Date('2026-12-06T00:00:00Z');

  expect(renderHeldDate(due, { valueType: 'DATE', value: wholeDay })).toBe(
    formatDateValue(wholeDay, false, true)
  );
});

it('shows a time added to a whole day while it saves', () => {
  const { hasTime: _, ...wholeDayDue } = due;
  const timed = new Date('2026-12-07T02:00:00Z');

  expect(
    renderHeldDate(
      { ...wholeDayDue, value: new Date('2026-12-06T00:00:00Z') },
      { valueType: 'DATE', value: timed, hasTime: true }
    )
  ).toBe(formatDateValue(timed, true, true));
});
