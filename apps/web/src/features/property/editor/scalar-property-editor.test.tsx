import { useListKeyBindings } from '@core/util/useListKeyBindings';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { CommandMenuShell, Dialog } from '@ui';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type {
  BooleanProperty,
  NumberProperty,
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
  StringProperty,
} from '../types';
import {
  BooleanPropertyEditor,
  ScalarPropertyEditor,
} from './scalar-property-editor';

const BASE_PROPERTY = {
  propertyId: 'prop-1',
  propertyDefinitionId: 'def-1',
  isMultiSelect: false,
  owner: { scope: 'team' as const, team_id: 'team-1' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
};

const EMPTY_STRING: StringProperty = {
  ...BASE_PROPERTY,
  displayName: 'Fleeb',
  valueType: 'STRING',
  value: null,
};

const EMPTY_NUMBER: NumberProperty = {
  ...BASE_PROPERTY,
  displayName: 'Deal Value',
  valueType: 'NUMBER',
  value: null,
};

const EMPTY_BOOLEAN: BooleanProperty = {
  ...BASE_PROPERTY,
  displayName: 'Enterprise Ready',
  valueType: 'BOOLEAN',
  value: null,
};

beforeAll(() => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal('scrollTo', () => {});
});

afterEach(() => {
  cleanup();
});

function renderScalar(options: {
  property: Property | PropertyDefinitionDomain;
  valueType: 'STRING' | 'NUMBER';
  selectedEntityCount?: number;
  onBack?: () => void;
}) {
  const [property, setProperty] = createSignal(options.property);
  const onSave = vi.fn<(value: PropertyApiValues) => void>();
  const onClose = vi.fn();

  render(() => (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      onEscapeKeyDown={(event) => {
        if (event.isComposing || event.keyCode === 229) {
          event.preventDefault();
        }
      }}
    >
      <CommandMenuShell depth={2}>
        <ScalarPropertyEditor
          property={property()}
          valueType={options.valueType}
          selectedEntityCount={options.selectedEntityCount ?? 1}
          onSave={onSave}
          setKeybindings={() => {}}
          onBack={options.onBack}
        />
      </CommandMenuShell>
    </Dialog>
  ));

  const input = screen.getByRole<HTMLInputElement>('textbox');
  return { input, onSave, onClose, setProperty };
}

function renderBoolean(options: {
  property: Property | PropertyDefinitionDomain;
  selectedEntityCount?: number;
  onBack?: () => void;
}) {
  const onSave = vi.fn<(value: PropertyApiValues) => void>();
  const onClose = vi.fn();

  render(() => (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <CommandMenuShell depth={2}>
        <BooleanPropertyEditor
          property={options.property}
          selectedEntityCount={options.selectedEntityCount ?? 1}
          onSave={onSave}
          setKeybindings={() => {}}
          onBack={options.onBack}
        />
      </CommandMenuShell>
    </Dialog>
  ));

  return { onSave, onClose };
}

describe('ScalarPropertyEditor', () => {
  it('shows the property name once without a redundant list row and disables Save while empty', () => {
    const { input, onSave } = renderScalar({
      property: EMPTY_STRING,
      valueType: 'STRING',
    });

    expect(screen.getAllByText('Fleeb')).toHaveLength(1);
    expect(screen.queryByRole('option')).toBeNull();

    const saveButton = screen.getByRole<HTMLButtonElement>('button', {
      name: /Save/,
    });
    expect(saveButton.disabled).toBe(true);

    fireEvent.submit(input.closest('form')!);
    expect(onSave).not.toHaveBeenCalled();
  });

  it('enables Save on input and submits trimmed text on Enter keydown', () => {
    const { input, onSave } = renderScalar({
      property: EMPTY_STRING,
      valueType: 'STRING',
    });

    fireEvent.input(input, { target: { value: '  Plumbus  ' } });
    const saveButton = screen.getByRole<HTMLButtonElement>('button', {
      name: /Save/,
    });
    expect(saveButton.disabled).toBe(false);

    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onSave).toHaveBeenCalledWith({
      valueType: 'STRING',
      value: 'Plumbus',
    });
  });

  it('pre-populates an existing string value and supports clearing via button or emptying the input', () => {
    const { input, onSave } = renderScalar({
      property: { ...EMPTY_STRING, value: 'Existing' },
      valueType: 'STRING',
    });

    expect(input.value).toBe('Existing');

    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(onSave).toHaveBeenCalledWith({ valueType: 'STRING', value: null });

    onSave.mockClear();
    fireEvent.input(input, { target: { value: '' } });
    expect(screen.getAllByRole('button', { name: /Clear/ })).toHaveLength(1);

    fireEvent.submit(input.closest('form')!);
    expect(onSave).toHaveBeenCalledWith({ valueType: 'STRING', value: null });
  });

  it('derives late-arriving and cleared saved values without clobbering user input', () => {
    const definition: PropertyDefinitionDomain = {
      id: 'def-1',
      displayName: 'Fleeb',
      valueType: 'STRING',
      isMultiSelect: false,
      isMetadata: false,
      isSystem: false,
      owner: { scope: 'team', team_id: 'team-1' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
    };

    const { input, setProperty } = renderScalar({
      property: definition,
      valueType: 'STRING',
    });
    expect(input.value).toBe('');

    setProperty({ ...EMPTY_STRING, value: 'Loaded' });
    expect(input.value).toBe('Loaded');

    // A live clear before the user edits also clears the derived field.
    setProperty({ ...EMPTY_STRING, value: null });
    expect(input.value).toBe('');

    fireEvent.input(input, { target: { value: 'User typed' } });
    setProperty({ ...EMPTY_STRING, value: 'Server refresh' });
    expect(input.value).toBe('User typed');
  });

  it('does not leak a single-item existing value when editing multiple entities', () => {
    const { input } = renderScalar({
      property: { ...EMPTY_STRING, value: 'Single item value' },
      valueType: 'STRING',
      selectedEntityCount: 2,
    });

    expect(input.value).toBe('');
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
  });

  it('keeps Save disabled on in-progress number prefixes without flashing an error until submit', () => {
    const { input, onSave } = renderScalar({
      property: EMPTY_NUMBER,
      valueType: 'NUMBER',
    });

    fireEvent.input(input, { target: { value: '-' } });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: /Save/ }).disabled
    ).toBe(true);

    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onSave).not.toHaveBeenCalled();
    expect(screen.getByRole('alert').textContent).toBe('Enter a valid number');

    fireEvent.input(input, { target: { value: '-42.5' } });
    expect(screen.queryByRole('alert')).toBeNull();
    expect(input.getAttribute('aria-invalid')).toBeNull();

    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onSave).toHaveBeenCalledWith({ valueType: 'NUMBER', value: -42.5 });
  });

  it('surfaces an alert for invalid number input immediately', () => {
    const { input, onSave } = renderScalar({
      property: EMPTY_NUMBER,
      valueType: 'NUMBER',
    });

    fireEvent.input(input, { target: { value: '12px' } });
    expect(screen.getByRole('alert').textContent).toBe('Enter a valid number');
    expect(input.getAttribute('aria-invalid')).toBe('true');

    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onSave).not.toHaveBeenCalled();
  });

  it('treats an existing numeric zero as populated and clearable', () => {
    const { input, onSave } = renderScalar({
      property: { ...EMPTY_NUMBER, value: 0 },
      valueType: 'NUMBER',
    });

    expect(input.value).toBe('0');
    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(onSave).toHaveBeenCalledWith({ valueType: 'NUMBER', value: null });
  });

  it('supports back navigation via Back button and unmodified non-repeat Backspace on empty input only', () => {
    const onBack = vi.fn();
    const { input } = renderScalar({
      property: EMPTY_STRING,
      valueType: 'STRING',
      onBack,
    });

    fireEvent.input(input, { target: { value: 'x' } });
    fireEvent.keyDown(input, { key: 'Backspace' });
    expect(onBack).not.toHaveBeenCalled();

    fireEvent.input(input, { target: { value: '' } });
    fireEvent.keyDown(input, { key: 'Backspace', repeat: true });
    fireEvent.keyDown(input, { key: 'Backspace', metaKey: true });
    fireEvent.keyDown(input, { key: 'Backspace', ctrlKey: true });
    fireEvent.keyDown(input, { key: 'Backspace', altKey: true });
    expect(onBack).not.toHaveBeenCalled();

    fireEvent.keyDown(input, { key: 'Backspace' });
    expect(onBack).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Back to properties' }));
    expect(onBack).toHaveBeenCalledTimes(2);
  });

  it('closes the dialog on Escape without saving, but keeps it open while an IME is composing', () => {
    const { input, onClose, onSave } = renderScalar({
      property: EMPTY_STRING,
      valueType: 'STRING',
    });

    fireEvent.input(input, { target: { value: 'Unsaved' } });
    input.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Escape',
        bubbles: true,
        cancelable: true,
        isComposing: true,
      })
    );
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.keyDown(input, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();
    expect(onSave).not.toHaveBeenCalled();
  });

  it('prevents Enter submission during IME composition including WebKit keyCode 229', () => {
    const { input, onSave } = renderScalar({
      property: EMPTY_STRING,
      valueType: 'STRING',
    });

    fireEvent.input(input, { target: { value: 'にほん' } });
    const composingEvent = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
      isComposing: true,
    });
    input.dispatchEvent(composingEvent);
    expect(composingEvent.defaultPrevented).toBe(true);

    const webkitEvent = new KeyboardEvent('keydown', {
      key: 'Enter',
      keyCode: 229,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(webkitEvent);
    expect(webkitEvent.defaultPrevented).toBe(true);
    expect(onSave).not.toHaveBeenCalled();
  });
});

describe('BooleanPropertyEditor', () => {
  it('offers True and False options without a text input and saves on click', () => {
    const { onSave } = renderBoolean({ property: EMPTY_BOOLEAN });

    expect(screen.getAllByText('Enterprise Ready')).toHaveLength(1);
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.queryByRole('option', { name: /Clear value/ })).toBeNull();

    fireEvent.click(screen.getByRole('option', { name: /True/ }));
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: true });

    onSave.mockClear();
    fireEvent.click(screen.getByRole('option', { name: /False/ }));
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: false });
  });

  it('remains keyboard-focusable via Tab and tracks aria-activedescendant', () => {
    const { onSave } = renderBoolean({
      property: { ...EMPTY_BOOLEAN, value: true },
      onBack: () => {},
    });

    const container = screen.getByLabelText('Enterprise Ready options');
    expect(container.tabIndex).toBe(0);
    expect(container.getAttribute('aria-activedescendant')).toBe(
      'property-boolean-option-0'
    );

    const backButton = screen.getByRole('button', {
      name: 'Back to properties',
    });
    backButton.focus();
    expect(document.activeElement).toBe(backButton);

    container.focus();
    expect(document.activeElement).toBe(container);
    fireEvent.keyDown(container, { key: 'ArrowDown' });
    expect(container.getAttribute('aria-activedescendant')).toBe(
      'property-boolean-option-1'
    );
    fireEvent.keyDown(container, { key: 'Enter' });
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: false });
  });

  it('does not show Clear value or pre-selected state when editing multiple entities', () => {
    renderBoolean({
      property: { ...EMPTY_BOOLEAN, value: true },
      selectedEntityCount: 2,
    });

    expect(screen.queryByRole('option', { name: /Clear value/ })).toBeNull();
  });

  it('supports arrow navigation, quick keys, clearing an existing value, and Backspace', () => {
    const onBack = vi.fn();
    const { onSave } = renderBoolean({
      property: { ...EMPTY_BOOLEAN, value: true },
      onBack,
    });

    const listbox = screen.getByRole('listbox');
    fireEvent.keyDown(listbox, { key: '1' });
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: true });

    onSave.mockClear();
    fireEvent.keyDown(listbox, { key: 'f' });
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: false });

    onSave.mockClear();
    fireEvent.click(screen.getByRole('option', { name: /Clear value/ }));
    expect(onSave).toHaveBeenCalledWith({ valueType: 'BOOLEAN', value: null });

    fireEvent.keyDown(listbox, { key: 'Backspace' });
    expect(onBack).toHaveBeenCalledOnce();
  });
});

describe('useListKeyBindings', () => {
  it('does not hijack Enter on header buttons while keeping Enter selection on the input', () => {
    const onSelect = vi.fn();
    const onBack = vi.fn();

    render(() => {
      const [container, setContainer] = createSignal<HTMLElement | undefined>();
      const setKeybindings = useListKeyBindings(container);
      setKeybindings({
        next: () => {},
        previous: () => {},
        select: onSelect,
      });

      return (
        <div ref={setContainer}>
          <button type="button" onClick={onBack}>
            Back
          </button>
          <input type="text" aria-label="Search" />
        </div>
      );
    });

    const backButton = screen.getByRole('button', { name: 'Back' });
    const buttonEnter = new KeyboardEvent('keydown', {
      key: 'Enter',
      bubbles: true,
      cancelable: true,
    });
    backButton.dispatchEvent(buttonEnter);
    expect(buttonEnter.defaultPrevented).toBe(false);
    expect(onSelect).not.toHaveBeenCalled();

    const search = screen.getByRole('textbox', { name: 'Search' });
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(onSelect).toHaveBeenCalledOnce();
  });
});
