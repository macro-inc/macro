import type { DateProperty } from '@property/types';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import type { TemplateDates } from '@service-storage/generated/schemas/templateDates';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createTemplateDateDefaults } from '../../primitives/date-defaults';
import { MobileTemplateDateEditor } from './template-date-editor';

const editor = vi.hoisted(() => ({ close: vi.fn() }));
vi.mock('@property/core/context', () => ({
  useProperty: () => ({ editorOpen: () => true, closeEditor: editor.close }),
}));
// Retain the real editor session; substitute only the overlay and selectable rows.
vi.mock('@components/app/mobile/PickerSheet', () => ({
  PickerSheet: {
    Root: (props: { children: JSX.Element; onCancel(): void }) => (
      <div>
        <button onClick={props.onCancel}>Cancel</button>
        {props.children}
      </div>
    ),
    Header: (props: { onDone(): void }) => (
      <button onClick={props.onDone}>Done</button>
    ),
    Body: (props: { children: JSX.Element }) => <div>{props.children}</div>,
  },
}));
vi.mock('@app/components/date-selector/date-selector', () => ({
  DateSelector: (props: {
    onSelect(value: TemplateDate): void;
    onClear(): void;
    onClose?(): void;
    closeOnSelect?: boolean;
  }) => (
    <>
      <button
        onClick={() => {
          props.onSelect({ type: 'relative', days: 7 });
          if (props.closeOnSelect !== false) props.onClose?.();
        }}
      >
        Choose week
      </button>
      <button
        onClick={() => {
          props.onClear();
          if (props.closeOnSelect !== false) props.onClose?.();
        }}
      >
        Clear
      </button>
    </>
  ),
}));

function setup(dates?: TemplateDates) {
  const due = new Date('2026-12-09T15:45:00Z');
  const write = vi.fn();
  const defaults = createTemplateDateDefaults({
    read: () => ({ start: null, due }),
    write,
    timeZone: () => 'UTC',
    initial: { dates, appliedAt: '2026-12-02T12:00:00Z' },
  });
  const property: DateProperty = {
    propertyId: 'due',
    propertyDefinitionId: 'due',
    displayName: 'Due date',
    isMultiSelect: false,
    owner: { scope: 'system' },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    valueType: 'DATE',
    value: due,
    hasTime: true,
  };
  render(() => (
    <MobileTemplateDateEditor
      property={property}
      field="due"
      defaults={defaults}
    />
  ));
  return { defaults, write };
}

beforeEach(() => editor.close.mockReset());
afterEach(cleanup);

it('keeps a phone rule tentative until Done', () => {
  const { defaults, write } = setup({
    start: null,
    due: { type: 'fixed', date: '2026-12-09' },
  });
  fireEvent.click(screen.getByText('Choose week'));
  expect(write).not.toHaveBeenCalled();
  expect(defaults.dates()?.due).toEqual({ type: 'fixed', date: '2026-12-09' });
  expect(editor.close).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText('Done'));
  expect(defaults.dates()?.due).toEqual({ type: 'relative', days: 7 });
  expect(write).toHaveBeenCalledOnce();
  expect(editor.close).toHaveBeenCalledOnce();
});

it('cancels a tentative clear without changing the stored rule', () => {
  const { defaults, write } = setup({
    start: null,
    due: { type: 'relative', days: 14 },
  });
  fireEvent.click(screen.getByText('Clear'));
  fireEvent.click(screen.getByText('Cancel'));
  expect(defaults.dates()?.due).toEqual({ type: 'relative', days: 14 });
  expect(write).not.toHaveBeenCalled();
  expect(editor.close).toHaveBeenCalledOnce();
});

it('commits a cleared rule only on Done', () => {
  const { defaults, write } = setup({
    start: null,
    due: { type: 'relative', days: 14 },
  });
  fireEvent.click(screen.getByText('Clear'));
  fireEvent.click(screen.getByText('Done'));
  expect(defaults.dates()?.due).toBeNull();
  expect(write).toHaveBeenCalledWith('due', null);
});

it('does not convert an untouched legacy timestamp when Done is pressed', () => {
  const { defaults, write } = setup();
  fireEvent.click(screen.getByText('Done'));
  expect(defaults.dates()).toBeUndefined();
  expect(write).not.toHaveBeenCalled();
});
