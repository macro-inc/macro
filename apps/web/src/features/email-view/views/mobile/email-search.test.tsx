import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createEmailSearchSuggestions } from '../../search/create-email-search-suggestions';
import {
  EmailMobileSearchField,
  EmailMobileSearchSuggestions,
} from './email-search';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
beforeEach(() => {
  localStorage.clear();
  // jsdom calls the page unfocused during a blur; a browser does only while
  // another window or app has the focus.
  vi.spyOn(document, 'hasFocus').mockReturnValue(true);
  localStorage.setItem(
    'macro:email:recent-searches:v1:user-a',
    JSON.stringify(['budget', 'invoice'])
  );
});

function renderPage(
  initialSearch = '',
  options: { hasResults?: boolean; restored?: boolean } = {}
) {
  const [search, setSearch] = createSignal(initialSearch);
  const onCancel = vi.fn();
  const onLeave = vi.fn();
  let input: HTMLInputElement | undefined;

  render(() => {
    const suggestions = createEmailSearchSuggestions({
      userId: () => 'user-a',
      search,
      setSearch,
      hasResults: () => options.hasResults ?? true,
      openedThread: () => undefined,
      isResult: () => true,
      scopeAvailable: () => true,
    });
    return (
      <>
        <EmailMobileSearchField
          ref={(element) => {
            input = element;
          }}
          search={search()}
          setSearch={setSearch}
          suggestions={suggestions}
          onCancel={onCancel}
          onLeave={onLeave}
          restored={options.restored}
        />
        <EmailMobileSearchSuggestions
          suggestions={suggestions}
          onPicked={() => input?.blur()}
        />
      </>
    );
  });

  const field = screen.getByRole<HTMLInputElement>('searchbox', {
    name: 'Search email',
  });
  return { field, search, onCancel, onLeave };
}

it('searches as you type and lists matching recent searches while focused', () => {
  const { field, search } = renderPage();
  expect(screen.queryByRole('option')).toBeNull();

  field.focus();
  expect(screen.getAllByRole('option').map((row) => row.textContent)).toEqual([
    'budget',
    'invoice',
  ]);

  fireEvent.input(field, { target: { value: 'inv' } });
  expect(search()).toBe('inv');
  expect(screen.getAllByRole('option').map((row) => row.textContent)).toEqual([
    'invoice',
  ]);
});

it('runs a picked recent search and drops the keyboard to show its results', () => {
  const { field, search } = renderPage();
  field.focus();
  // A press on a row keeps the field's focus (and the iOS keyboard) up to
  // the pick; iOS still sends mousedown after a cancelled pointerdown.
  const row = screen.getByRole('option', { name: 'budget' });
  expect(fireEvent.pointerDown(row)).toBe(false);
  expect(fireEvent.mouseDown(row)).toBe(false);

  fireEvent.click(screen.getByRole('option', { name: 'budget' }));

  expect(search()).toBe('budget');
  expect(document.activeElement).not.toBe(field);
});

it('clears the field without leaving it, Cancel ends the search and Escape leaves keeping it', () => {
  const { field, search, onCancel, onLeave } = renderPage('budget');
  field.focus();

  const clear = screen.getByRole('button', { name: 'Clear search' });
  expect(fireEvent.pointerDown(clear)).toBe(false);
  expect(fireEvent.mouseDown(clear)).toBe(false);
  fireEvent.click(clear);
  expect(search()).toBe('');
  expect(document.activeElement).toBe(field);

  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(onCancel).toHaveBeenCalledOnce();

  // Android Back arrives as this Escape; it must be marked handled.
  expect(fireEvent.keyDown(field, { key: 'Escape' })).toBe(false);
  expect(onLeave).toHaveBeenCalledOnce();
  expect(onCancel).toHaveBeenCalledOnce();
});

it('selects a search it opens on again, once, so typing replaces it', () => {
  const { field } = renderPage('budget', { restored: true });

  field.focus();
  expect([field.selectionStart, field.selectionEnd]).toEqual([0, 6]);

  field.setSelectionRange(6, 6);
  field.blur();
  field.focus();
  expect([field.selectionStart, field.selectionEnd]).toEqual([6, 6]);
});

it('finishes a picked view as text in the field, marked as an operator, and keeps the keyboard up', () => {
  const { field, search } = renderPage();
  // The operators drawn behind the field, not the rows under it.
  const drawnInField = () =>
    field.parentElement?.querySelector('[data-search-operator]');
  field.focus();
  fireEvent.input(field, { target: { value: 'invoice in:se' } });
  expect(drawnInField()).toBeNull();

  fireEvent.click(screen.getByRole('option', { name: 'in:sent' }));
  expect(search()).toBe('invoice in:sent ');
  expect(document.activeElement).toBe(field);
  expect((field as HTMLInputElement).value).toBe('invoice in:sent ');
  expect(drawnInField()?.textContent).toBe('in:sent');

  // Ordinary text: deleting into the operator unmarks it.
  fireEvent.input(field, { target: { value: 'invoice in:sen' } });
  expect(drawnInField()).toBeNull();
});

it('picks a listed view from a hardware keyboard and keeps the keyboard up', () => {
  const { field, search } = renderPage();
  field.focus();
  fireEvent.input(field, { target: { value: 'invoice in:s' } });

  // Signal, Sent, Shared: the second row is Sent.
  fireEvent.keyDown(field, { key: 'ArrowDown' });
  fireEvent.keyDown(field, { key: 'ArrowDown' });
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(search()).toBe('invoice in:sent ');
  expect(document.activeElement).toBe(field);
});

it('takes ArrowUp from the field to the last listed row, not to the field start', () => {
  const { field, search } = renderPage();
  field.focus();
  fireEvent.input(field, { target: { value: 'invoice in:s' } });
  expect(screen.queryByRole('option', { selected: true })).toBeNull();

  // Shift+ArrowUp still selects the field's text.
  expect(fireEvent.keyDown(field, { key: 'ArrowUp', shiftKey: true })).toBe(
    true
  );
  expect(screen.queryByRole('option', { selected: true })).toBeNull();

  // Signal, Sent, Shared: ArrowUp from the field lands on Shared.
  expect(fireEvent.keyDown(field, { key: 'ArrowUp' })).toBe(false);
  expect(screen.getByRole('option', { selected: true }).textContent).toBe(
    'in:shared'
  );
  expect(fireEvent.keyDown(field, { key: 'ArrowUp' })).toBe(false);
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(search()).toBe('invoice in:sent ');
  expect(document.activeElement).toBe(field);
});

it('remembers the search it is left with', async () => {
  const { field } = renderPage();
  field.focus();
  fireEvent.input(field, { target: { value: 'quarterly report' } });
  field.blur();
  // Leaving saves the search a microtask later.
  await Promise.resolve();
  // The list leaves out the text already typed, so start from an empty field.
  fireEvent.input(field, { target: { value: '' } });

  field.focus();
  expect(screen.getAllByRole('option').map((row) => row.textContent)).toEqual([
    'quarterly report',
    'budget',
    'invoice',
  ]);
});

it('remembers the search on Search, before its results arrive', () => {
  const { field } = renderPage('', { hasResults: false });
  field.focus();
  fireEvent.input(field, { target: { value: 'quarterly report' } });
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(document.activeElement).not.toBe(field);
  fireEvent.input(field, { target: { value: '' } });

  field.focus();
  expect(screen.getAllByRole('option').map((row) => row.textContent)).toEqual([
    'quarterly report',
    'budget',
    'invoice',
  ]);
});

it('opens Search tips from the empty field, where typed text gets its X', () => {
  // jsdom has neither ResizeObserver nor scrolling; the sheet uses both.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.stubGlobal('scrollTo', vi.fn());
  const { field } = renderPage();
  field.focus();
  expect(screen.queryByRole('button', { name: 'Clear search' })).toBeNull();

  fireEvent.click(screen.getByRole('button', { name: 'Search tips' }));
  expect(screen.getByText('has:attachment')).toBeTruthy();
  expect(screen.getByText('With attachments')).toBeTruthy();
  expect(
    screen.getByRole('button', { name: 'All search operators' })
  ).toBeTruthy();

  fireEvent.input(field, { target: { value: 'budget' } });
  expect(screen.queryByRole('button', { name: 'Search tips' })).toBeNull();
  expect(screen.getByRole('button', { name: 'Clear search' })).toBeTruthy();
});

it('keeps the keyboard up for the Enter that commits a composition', () => {
  const { field } = renderPage('zhong');
  field.focus();

  fireEvent.keyDown(field, { key: 'Enter', keyCode: 229 });
  expect(document.activeElement).toBe(field);

  fireEvent.keyDown(field, { key: 'Enter' });
  expect(document.activeElement).not.toBe(field);
});

it('leaves the page on Escape after Search has dropped focus from the field', () => {
  const { field, onLeave } = renderPage('budget');
  field.focus();
  fireEvent.keyDown(field, { key: 'Enter' });
  expect(document.activeElement).not.toBe(field);

  expect(fireEvent.keyDown(document.body, { key: 'Escape' })).toBe(false);
  expect(onLeave).toHaveBeenCalledOnce();
});

it('leaves Escape to an open menu, another field and a composition', () => {
  const { field, onCancel, onLeave } = renderPage('budget');
  const menu = document.createElement('div');
  menu.tabIndex = -1;
  const other = document.createElement('textarea');
  document.body.append(menu, other);

  fireEvent.keyDown(menu, { key: 'Escape' });
  fireEvent.keyDown(other, { key: 'Escape' });
  field.focus();
  fireEvent.keyDown(field, { key: 'Escape', isComposing: true });

  expect(onLeave).not.toHaveBeenCalled();
  expect(onCancel).not.toHaveBeenCalled();
  menu.remove();
  other.remove();
});
