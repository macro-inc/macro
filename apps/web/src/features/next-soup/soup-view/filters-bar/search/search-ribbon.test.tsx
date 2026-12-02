import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, type ParentProps } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const soup = vi.hoisted(() => ({
  text: (() => '') as () => string,
  setText: (_text: string) => {},
  focusSearchField: () => {},
}));

vi.mock('../../soup-view-context', () => ({
  useSoupView: () => ({
    searchText: () => soup.text(),
    setSearchText: (text: string) => soup.setText(text),
    searchBindings: () => [],
    focusSearchField: () => soup.focusSearchField(),
  }),
}));
vi.mock('@components/app/split-layout/components/SplitToolbar', () => ({
  SplitToolbarLeft: (props: ParentProps) => <>{props.children}</>,
}));

import { SearchRibbon } from './search-ribbon';

let motionStyles: HTMLStyleElement;
beforeEach(() => {
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
  vi.stubGlobal('scrollTo', vi.fn());
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  // jsdom has no PointerEvent; Kobalte reads a press's pointerType and button.
  if (typeof window.PointerEvent === 'undefined')
    vi.stubGlobal(
      'PointerEvent',
      class extends MouseEvent {
        pointerType: string;
        constructor(type: string, init: PointerEventInit = {}) {
          super(type, init);
          this.pointerType = init.pointerType ?? '';
        }
      }
    );
});
afterEach(() => {
  cleanup();
  motionStyles.remove();
  vi.unstubAllGlobals();
});

/** Renders the ribbon over a search field holding `initial`. */
function renderRibbon(initial = '') {
  const [text, setText] = createSignal(initial);
  const focus = vi.fn();
  soup.text = text;
  soup.setText = setText;
  soup.focusSearchField = focus;
  render(() => <SearchRibbon />);
  return { text, focus };
}

const filters = () => screen.getByRole('group', { name: 'Search filters' });
const filterNames = () =>
  [...filters().querySelectorAll('button')].map((button) =>
    button.textContent?.trim()
  );

it('picks a kind from its tab, writing it into the field', () => {
  const { text } = renderRibbon('launch');
  fireEvent.click(screen.getByRole('radio', { name: 'Email' }));
  expect(text()).toBe('type:email launch ');
});

it('offers the filters of the tab the field picks', () => {
  renderRibbon('type:task');
  expect(filterNames()).toEqual([
    'Assigned to me',
    'Assignee',
    'Status',
    'Priority',
  ]);
});

it('toggles Unread and Assigned to me, showing which are on', () => {
  const { text } = renderRibbon('type:task');
  const mine = screen.getByRole('button', { name: 'Assigned to me' });
  expect(mine.getAttribute('aria-pressed')).toBe('false');
  fireEvent.click(mine);
  expect(text()).toBe('type:task assignee:me ');
  expect(mine.getAttribute('aria-pressed')).toBe('true');
  fireEvent.click(mine);
  expect(text()).toBe('type:task ');
});

it('starts a filter’s operator in the field, where its suggestions open', () => {
  const { text, focus } = renderRibbon('type:task launch');
  fireEvent.click(screen.getByRole('button', { name: 'Status' }));
  expect(text()).toBe('type:task launch status:');
  expect(focus).toHaveBeenCalled();
});

it('picks a date span from Date’s menu, and picks it off again', async () => {
  const { text } = renderRibbon('type:email');
  const pickSpan = async (trigger: HTMLElement) => {
    trigger.focus();
    fireEvent.keyDown(trigger, { key: 'Enter' });
    const span = await screen.findByRole('menuitem', { name: /Last 7 days/ });
    span.focus();
    fireEvent.keyDown(span, { key: 'Enter' });
  };
  await pickSpan(screen.getByRole('button', { name: 'Date' }));
  await waitFor(() => expect(text()).toBe('type:email newer_than:7d '));
  // The set span names the filter once its menu has closed.
  await pickSpan(await screen.findByRole('button', { name: 'Last 7 days' }));
  await waitFor(() => expect(text()).toBe('type:email '));
});

it('replaces a date that isn’t one of the menu’s spans with the span picked', async () => {
  const { text } = renderRibbon('type:email older_than:7d');
  const trigger = screen.getByRole('button', { name: 'older_than:7d' });
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  const span = await screen.findByRole('menuitem', { name: /Last 7 days/ });
  span.focus();
  fireEvent.keyDown(span, { key: 'Enter' });
  await waitFor(() => expect(text()).toBe('type:email newer_than:7d '));
});
