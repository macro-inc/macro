import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { triggerFocusInput, triggerFocusNewElement } from './focusInput';

const touch = vi.hoisted(() => ({ isTouchDevice: vi.fn(() => false) }));
vi.mock('@core/mobile/isTouchDevice', () => touch);
const platform = vi.hoisted(() => ({ isPlatform: vi.fn(() => false) }));
vi.mock('@core/util/platform', () => platform);

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  window.dispatchEvent(new Event('beforeunload'));
  document.body.replaceChildren();
  vi.useRealTimers();
  vi.restoreAllMocks();
  touch.isTouchDevice.mockReturnValue(false);
  platform.isPlatform.mockReturnValue(false);
});

it('transfers focus once despite several mutations before the timer runs', async () => {
  const input = document.createElement('input');
  Object.defineProperty(input, 'offsetParent', { value: document.body });
  const focus = vi.spyOn(input, 'focus');
  triggerFocusInput(() => document.querySelector('input'));
  document.body.append(input);
  await Promise.resolve();
  document.body.append(document.createElement('div'));
  await Promise.resolve();
  document.body.append(document.createElement('div'));
  await Promise.resolve();
  vi.runAllTimers();
  expect(focus).toHaveBeenCalledOnce();
  expect(document.activeElement).toBe(input);
});

it('cancels a queued focus transfer when the page unloads', async () => {
  const input = document.createElement('input');
  Object.defineProperty(input, 'offsetParent', { value: document.body });
  const focus = vi.spyOn(input, 'focus');
  triggerFocusInput(() => document.querySelector('input'));
  document.body.append(input);
  await Promise.resolve();
  window.dispatchEvent(new Event('beforeunload'));
  vi.runAllTimers();
  expect(focus).not.toHaveBeenCalled();
});

function mountField() {
  const input = document.createElement('input');
  input.setAttribute('data-field', '');
  Object.defineProperty(input, 'offsetParent', { value: document.body });
  document.body.append(input);
  return input;
}

it('focuses the newly mounted match, not one already on the page', async () => {
  const closing = mountField();
  const closingFocus = vi.spyOn(closing, 'focus');
  triggerFocusNewElement('[data-field]');
  const opened = mountField();
  await Promise.resolve();
  vi.runAllTimers();
  expect(closingFocus).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(opened);
});

it('leaves focus to the opened view without a touch screen when touchOnly', async () => {
  triggerFocusNewElement('[data-field]', { touchOnly: true });
  const opened = mountField();
  await Promise.resolve();
  vi.runAllTimers();
  expect(document.activeElement).not.toBe(opened);
});

it('focuses on a touch screen when touchOnly', async () => {
  touch.isTouchDevice.mockReturnValue(true);
  triggerFocusNewElement('[data-field]', { touchOnly: true });
  const opened = mountField();
  await Promise.resolve();
  vi.runAllTimers();
  expect(document.activeElement).toBe(opened);
});

it('leaves a stand-in already holding the keyboard alone', async () => {
  const standIn = document.createElement('input');
  standIn.setAttribute('data-focus-stand-in', '');
  document.body.append(standIn);
  standIn.focus();
  triggerFocusNewElement('[data-field]');
  mountField();
  await Promise.resolve();
  vi.runAllTimers();
  expect(document.activeElement).toBe(standIn);
});

/** Opens on iOS, where a stand-in holds the keyboard, and types into it. */
function typeIntoStandIn(text: string, carryTypedText?: boolean) {
  platform.isPlatform.mockReturnValue(true);
  triggerFocusInput(
    () => document.querySelector<HTMLElement>('[data-search]'),
    undefined,
    { carryTypedText }
  );
  const standIn = document.activeElement;
  if (!(standIn instanceof HTMLInputElement)) throw new Error('no stand-in');
  expect(standIn.hasAttribute('data-focus-stand-in')).toBe(true);
  standIn.value = text;
}

function mountSearch(value = '') {
  const search = mountField();
  search.removeAttribute('data-field');
  search.setAttribute('data-search', '');
  search.type = 'text';
  search.value = value;
  return search;
}

it('hands what was typed into the stand-in on to the search when asked', async () => {
  typeIntoStandIn('acm', true);
  const search = mountSearch();
  const typed = vi.fn();
  search.addEventListener('input', () => typed(search.value));
  await Promise.resolve();
  vi.runAllTimers();
  expect(document.activeElement).toBe(search);
  expect(search.value).toBe('acm');
  expect(search.selectionStart).toBe(3);
  expect(typed).toHaveBeenCalledExactlyOnceWith('acm');
  expect(document.querySelector('[data-focus-stand-in]')).toBeNull();
});

it("hands on only the latest opening's text when one was cancelled before its search mounted", async () => {
  typeIntoStandIn('old', true);
  typeIntoStandIn('new', true);
  const search = mountSearch();
  await Promise.resolve();
  vi.runAllTimers();
  expect(search.value).toBe('new');
  expect(document.activeElement).toBe(search);
});

it('leaves the search as it is unless asked, and never replaces its text', async () => {
  typeIntoStandIn('acm');
  const search = mountSearch();
  await Promise.resolve();
  vi.runAllTimers();
  expect(document.activeElement).toBe(search);
  expect(search.value).toBe('');

  document.body.replaceChildren();
  typeIntoStandIn('acm', true);
  const filled = mountSearch('globex');
  await Promise.resolve();
  vi.runAllTimers();
  expect(filled.value).toBe('globex');
});
