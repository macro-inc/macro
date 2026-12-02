import { PropertyDateSelector } from '@property/editors/selectors/PropertyDateSelector';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DateSelector } from './date-selector';

class ObserverStub {
  observe() {}
  disconnect() {}
}

beforeEach(() => {
  vi.stubGlobal('IntersectionObserver', ObserverStub);
  vi.stubGlobal('ResizeObserver', ObserverStub);
  Element.prototype.scrollIntoView = vi.fn();
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 11, 2, 12));
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('source-agnostic date list', () => {
  function setup(closeOnSelect = true) {
    const select = vi.fn();
    const clear = vi.fn();
    const close = vi.fn();
    const custom = vi.fn();
    const [query, setQuery] = createSignal('');
    render(() => (
      <DateSelector
        options={[
          { value: 'a', displayText: 'First' },
          { value: 'b', displayText: 'Second' },
        ]}
        query={query()}
        onQueryChange={setQuery}
        currentLabel="Current value"
        placeholder="Find date"
        hasClear
        onSelect={select}
        onClear={clear}
        onClose={close}
        onCustomDate={custom}
        closeOnSelect={closeOnSelect}
      />
    ));
    const input = screen.getByPlaceholderText('Find date');
    input.focus();
    return { input, select, clear, close, custom };
  }

  it('selects source values using arrows and ctrl+j/k', () => {
    const view = setup();
    fireEvent.keyDown(view.input, { key: 'ArrowDown' });
    fireEvent.keyDown(view.input, { key: 'Enter' });
    expect(view.select).toHaveBeenLastCalledWith('b');
    fireEvent.keyDown(view.input, { key: 'k', ctrlKey: true });
    fireEvent.keyDown(view.input, { key: 'Enter' });
    expect(view.select).toHaveBeenLastCalledWith('a');
    fireEvent.keyDown(view.input, { key: 'j', ctrlKey: true });
    fireEvent.keyDown(view.input, { key: 'Enter' });
    expect(view.select).toHaveBeenLastCalledWith('b');
  });

  it('wraps to Clear and reaches Custom date without a source-specific parser', () => {
    const view = setup();
    fireEvent.keyDown(view.input, { key: 'ArrowUp' });
    fireEvent.keyDown(view.input, { key: 'Enter' });
    expect(view.clear).toHaveBeenCalledOnce();
    fireEvent.keyDown(view.input, { key: 'ArrowUp' });
    fireEvent.keyDown(view.input, { key: 'Enter' });
    expect(view.custom).toHaveBeenCalledOnce();
  });

  it('clears on empty Backspace without closing and leaves text deletion native', () => {
    const view = setup();
    fireEvent.keyDown(view.input, { key: 'Backspace' });
    expect(view.clear).toHaveBeenCalledOnce();
    expect(view.close).not.toHaveBeenCalled();
    fireEvent.input(view.input, { target: { value: '10' } });
    fireEvent.keyDown(view.input, { key: 'Backspace' });
    expect(view.clear).toHaveBeenCalledOnce();
  });

  it('lets sheets defer picks while Escape still cancels', () => {
    const view = setup(false);
    fireEvent.click(screen.getByText('Second'));
    expect(view.select).toHaveBeenCalledWith('b');
    expect(view.close).not.toHaveBeenCalled();
    fireEvent.keyDown(view.input, { key: 'Escape' });
    expect(view.close).toHaveBeenCalledOnce();
  });

  it('keeps keyboard selection valid when a sheet clears its current date', () => {
    const custom = vi.fn();
    const [hasClear, setHasClear] = createSignal(true);
    render(() => (
      <DateSelector
        options={[{ value: 'a', displayText: 'First' }]}
        query=""
        onQueryChange={() => {}}
        currentLabel="Current value"
        placeholder="Pick date"
        hasClear={hasClear()}
        onSelect={() => {}}
        onClear={() => setHasClear(false)}
        onCustomDate={custom}
        closeOnSelect={false}
        initialIndex={2}
      />
    ));
    const input = screen.getByPlaceholderText('Pick date');
    input.focus();
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(custom).toHaveBeenCalledOnce();
  });

  it('does not consume another text fields keyboard events', () => {
    const view = setup();
    const other = document.createElement('input');
    document.body.append(other);
    other.focus();
    fireEvent.keyDown(other, { key: 'Backspace' });
    fireEvent.keyDown(other, { key: 'Enter' });
    expect(view.clear).not.toHaveBeenCalled();
    expect(view.select).not.toHaveBeenCalled();
    other.remove();
  });
});

describe('ordinary property date adapter', () => {
  it('retains duration search and close behavior', () => {
    const select = vi.fn();
    const close = vi.fn();
    render(() => (
      <PropertyDateSelector
        property={{ displayName: 'Due Date' }}
        initialQuery="3d"
        onSelectDate={select}
        onClose={close}
      />
    ));
    fireEvent.click(screen.getByText('3d (3 days from now)'));
    expect(select).toHaveBeenCalledWith(new Date(2026, 11, 5, 12));
    expect(close).toHaveBeenCalledOnce();
  });

  it('retains clearing without dismissing an ordinary property editor', () => {
    const select = vi.fn();
    const close = vi.fn();
    render(() => (
      <PropertyDateSelector
        property={{ displayName: 'Due Date' }}
        selectedDate={new Date(2026, 11, 8)}
        onSelectDate={select}
        onClose={close}
      />
    ));
    const input = screen.getByPlaceholderText('Set due date...');
    input.focus();
    fireEvent.keyDown(input, { key: 'Backspace' });
    expect(select).toHaveBeenCalledWith(null);
    expect(close).not.toHaveBeenCalled();
  });
});
