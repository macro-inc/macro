import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, type ParentProps } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  PropertyRootContext,
  type PropertyRootContextValue,
} from '../../core/context';
import type { DateProperty } from '../../types';
import type { DateField } from '../../utils/start-due';
import { StartDueEditor, type StartDueEditorProps } from './StartDueEditor';

vi.mock('../../utils', async () => ({
  ...(await import('../../utils/typeGuards')),
  ...(await import('../../utils/formatting')),
}));

// The real editor and selector; the popover is a plain container here.
vi.mock('./EditorPopover', () => ({
  EditorPopover: (props: ParentProps) => (
    <div role="dialog">{props.children}</div>
  ),
}));

class ObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

function dateProperty(
  id: string,
  displayName: string,
  value: Date | null
): DateProperty {
  return {
    propertyId: id,
    propertyDefinitionId: id,
    displayName,
    isMultiSelect: false,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    valueType: 'DATE',
    value,
  };
}

const start = dateProperty('start', 'Start Date', new Date(2026, 10, 23));
const due = dateProperty('due', 'Due Date', new Date(2026, 10, 27));
const endOfDay = (day: number) => new Date(2026, 10, day, 23, 59, 59, 999);

function setup(options: {
  field: DateField;
  onSave: PropertyRootContextValue['onSave'];
  ends?: { start?: DateProperty; due: DateProperty };
}) {
  const ends = options.ends ?? { start, due };
  const saveOther = vi
    .fn<StartDueEditorProps['saveOther']>()
    .mockResolvedValue(undefined);
  const [editorOpen, setEditorOpen] = createSignal(true);
  const context: PropertyRootContextValue = {
    property: () => ends[options.field] ?? due,
    pickedEntityName: () => undefined,
    canEdit: () => true,
    editorOpen,
    openEditor: () => setEditorOpen(true),
    editorSection: () => undefined,
    closeEditor: () => setEditorOpen(false),
    restoreFocus: () => {},
    onSave: options.onSave,
  };
  render(() => (
    <PropertyRootContext.Provider value={context}>
      <StartDueEditor
        field={options.field}
        other={() => ends[options.field === 'start' ? 'due' : 'start']}
        saveOther={saveOther}
      />
    </PropertyRootContext.Provider>
  ));
  return { saveOther, editorOpen };
}

const search = () => screen.getByPlaceholderText(/^Set /);

function pickInCalendar(date: number) {
  fireEvent.click(screen.getByRole('option', { name: 'Pick a date…' }));
  const cell = screen
    .getAllByRole('gridcell', { name: String(date) })
    .find((candidate) => !candidate.hasAttribute('disabled'));
  if (!cell) throw new Error(`No day ${date} in this month`);
  fireEvent.click(cell);
}

beforeEach(() => {
  vi.stubGlobal('IntersectionObserver', ObserverStub);
  Element.prototype.scrollIntoView = vi.fn();
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 10, 20, 10));
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('saves only its own date from a suggestion, and closes', async () => {
  const onSave = vi.fn(async () => {});
  const { saveOther, editorOpen } = setup({ field: 'due', onSave });

  fireEvent.click(screen.getByRole('option', { name: /^In 1 week/ }));

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 27, 10),
    })
  );
  expect(saveOther).not.toHaveBeenCalled();
  expect(editorOpen()).toBe(false);
});

it('saves the start it pulls back before the due date picked before it', async () => {
  const onSave = vi.fn(async () => {});
  const { saveOther } = setup({ field: 'due', onSave });

  pickInCalendar(18);

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 18),
    })
  );
  expect(saveOther).toHaveBeenCalledWith(start, {
    valueType: 'DATE',
    value: new Date(2026, 10, 18),
  });
  expect(saveOther.mock.invocationCallOrder[0]).toBeLessThan(
    onSave.mock.invocationCallOrder[0] ?? 0
  );
});

it('saves the due date it moves before a start picked past it', async () => {
  const onSave = vi.fn(async () => {});
  const { saveOther } = setup({ field: 'start', onSave });

  pickInCalendar(30);

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(start, {
      valueType: 'DATE',
      value: new Date(2026, 10, 30),
    })
  );
  expect(saveOther).toHaveBeenCalledWith(due, {
    valueType: 'DATE',
    value: new Date(2026, 11, 4),
  });
  expect(saveOther.mock.invocationCallOrder[0]).toBeLessThan(
    onSave.mock.invocationCallOrder[0] ?? 0
  );
});

it('saves a time on its own date only with Add time, and lists its times', async () => {
  const onSave = vi.fn(async () => {});
  const { saveOther, editorOpen } = setup({ field: 'due', onSave });

  fireEvent.click(screen.getByRole('option', { name: 'Add time' }));

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 27, 11),
      hasTime: true,
    })
  );
  expect(saveOther).not.toHaveBeenCalled();
  expect(editorOpen()).toBe(true);
  expect(search().getAttribute('placeholder')).toBe('Set due time…');
});

it('shows the date without a time again when saving Add time fails', async () => {
  setup({
    field: 'due',
    onSave: vi.fn(async () => Promise.reject(new Error())),
  });

  fireEvent.click(screen.getByRole('option', { name: 'Add time' }));

  await waitFor(() =>
    expect(search().getAttribute('placeholder')).toBe('Set due date…')
  );
});

it('saves in the order the changes were made, even while an earlier save is pending', async () => {
  const cleared = Promise.withResolvers<void>();
  const onSave = vi
    .fn<NonNullable<PropertyRootContextValue['onSave']>>()
    .mockReturnValueOnce(cleared.promise)
    .mockResolvedValue(undefined);
  setup({ field: 'due', onSave });

  fireEvent.keyDown(search(), { key: 'Backspace' });
  fireEvent.click(screen.getByRole('option', { name: 'Add time' }));
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

  cleared.resolve();
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  expect(onSave.mock.calls.map(([, saved]) => saved)).toEqual([
    { valueType: 'DATE', value: null },
    { valueType: 'DATE', value: new Date(2026, 10, 23, 11), hasTime: true },
  ]);
});

it('keeps a newer change on screen when an older save of the same date fails', async () => {
  const cleared = Promise.withResolvers<void>();
  const onSave = vi
    .fn<NonNullable<PropertyRootContextValue['onSave']>>()
    .mockReturnValueOnce(cleared.promise)
    .mockResolvedValue(undefined);
  setup({ field: 'due', onSave });

  fireEvent.keyDown(search(), { key: 'Backspace' });
  fireEvent.click(screen.getByRole('option', { name: 'Add time' }));
  cleared.reject(new Error());

  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  expect(search().getAttribute('placeholder')).toBe('Set due time…');
});

it("holds a whole-day due picked on a timed start's day at the end of that day, without a time", async () => {
  const timedStart = {
    ...start,
    value: new Date(2026, 10, 26, 14),
    hasTime: true,
  };
  const wholeDayDue = { ...due, value: endOfDay(28) };
  const onSave = vi.fn(async () => {});
  const { saveOther } = setup({
    field: 'due',
    onSave,
    ends: { start: timedStart, due: wholeDayDue },
  });

  pickInCalendar(26);

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(wholeDayDue, {
      valueType: 'DATE',
      value: endOfDay(26),
    })
  );
  expect(saveOther).not.toHaveBeenCalled();
});

it('saves a timed start it pulls back with its time', async () => {
  const timedStart = {
    ...start,
    value: new Date(2026, 10, 26, 14),
    hasTime: true,
  };
  const wholeDayDue = { ...due, value: endOfDay(28) };
  const onSave = vi.fn(async () => {});
  const { saveOther } = setup({
    field: 'due',
    onSave,
    ends: { start: timedStart, due: wholeDayDue },
  });

  pickInCalendar(24);

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(wholeDayDue, {
      valueType: 'DATE',
      value: endOfDay(24),
    })
  );
  expect(saveOther).toHaveBeenCalledWith(timedStart, {
    valueType: 'DATE',
    value: new Date(2026, 10, 24, 14),
    hasTime: true,
  });
});

it('picks a due date for an entity without a Start Date property, leaving it alone', async () => {
  const onSave = vi.fn(async () => {});
  const { saveOther } = setup({ field: 'due', onSave, ends: { due } });

  pickInCalendar(18);

  await waitFor(() =>
    expect(onSave).toHaveBeenCalledWith(due, {
      valueType: 'DATE',
      value: new Date(2026, 10, 18),
    })
  );
  expect(saveOther).not.toHaveBeenCalled();
});
