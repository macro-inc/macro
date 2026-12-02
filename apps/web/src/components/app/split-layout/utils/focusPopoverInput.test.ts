import { scrollToFocusedInput } from '@components/app/mobile/MobileDrawer';
import { afterEach, expect, it, vi } from 'vitest';
import { focusPopoverInput } from './focusPopoverInput';

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  document.body.replaceChildren();
});

function popover(markup: string) {
  const container = document.createElement('div');
  container.innerHTML = markup;
  document.body.append(container);
  return container;
}

const initialFocus = () => new Event('initial-focus', { cancelable: true });

it('focuses a declared input in place of the first control', () => {
  const container = popover('<button>Close</button><input autofocus />');
  const event = initialFocus();
  focusPopoverInput(event, container);
  expect(document.activeElement).toBe(container.querySelector('input'));
  expect(event.defaultPrevented).toBe(true);
});

it('leaves focus with a field the content already focused', () => {
  const container = popover(
    '<button>Close</button><div contenteditable="true"></div>'
  );
  const title = container.querySelector<HTMLElement>('[contenteditable]');
  title?.focus();
  const event = initialFocus();
  focusPopoverInput(event, container);
  expect(document.activeElement).toBe(title);
  expect(event.defaultPrevented).toBe(true);
});

it("leaves focus with the opening tap's stand-in input", () => {
  const container = popover('<button>Close</button>');
  const standIn = document.createElement('input');
  standIn.setAttribute('data-focus-stand-in', '');
  document.body.append(standIn);
  standIn.focus();
  const event = initialFocus();
  focusPopoverInput(event, container);
  expect(document.activeElement).toBe(standIn);
  expect(event.defaultPrevented).toBe(true);
});

it('leaves a field outside the popover to the default focus', () => {
  const outside = document.createElement('input');
  document.body.append(outside);
  outside.focus();
  const event = initialFocus();
  focusPopoverInput(event, popover('<button>Close</button>'));
  expect(event.defaultPrevented).toBe(false);
});

it('keeps a visible drawer field in place instead of aligning it to the top', () => {
  vi.useFakeTimers();
  const drawer = popover('<div data-drawer-scroll-body><input /></div>');
  const body = drawer.querySelector<HTMLElement>('[data-drawer-scroll-body]');
  const input = drawer.querySelector('input');
  if (!body || !input) throw new Error('Drawer field is missing');
  body.scrollTop = 120;
  body.getBoundingClientRect = () => new DOMRect(0, 100, 300, 400);
  input.getBoundingClientRect = () => new DOMRect(0, 200, 200, 24);
  body.scrollTo = vi.fn();
  drawer.scrollTo = vi.fn();
  drawer.addEventListener('focusin', scrollToFocusedInput);
  input.focus({ preventScroll: true });
  vi.advanceTimersByTime(300);
  expect(body.scrollTo).not.toHaveBeenCalled();
  expect(drawer.scrollTo).not.toHaveBeenCalled();
  expect(body.scrollTop).toBe(120);
});

it('reveals only the covered part of the latest focused drawer field', () => {
  vi.useFakeTimers();
  const drawer = popover(
    '<div data-drawer-scroll-body><input /><input /></div>'
  );
  const body = drawer.querySelector<HTMLElement>('[data-drawer-scroll-body]');
  const [first, second] = drawer.querySelectorAll('input');
  if (!body || !first || !second) throw new Error('Drawer fields are missing');
  body.scrollTop = 120;
  body.getBoundingClientRect = () => new DOMRect(0, 100, 300, 400);
  first.getBoundingClientRect = () => new DOMRect(0, 200, 200, 24);
  second.getBoundingClientRect = () => new DOMRect(0, 480, 200, 24);
  body.scrollTo = vi.fn();
  drawer.scrollTo = vi.fn();
  drawer.addEventListener('focusin', scrollToFocusedInput);
  first.focus({ preventScroll: true });
  second.focus({ preventScroll: true });
  vi.advanceTimersByTime(300);
  expect(body.scrollTo).toHaveBeenCalledExactlyOnceWith({
    top: 132,
    behavior: 'smooth',
  });
  expect(drawer.scrollTo).not.toHaveBeenCalled();
});

it('respects bottom overlays reserved by the drawer scroll container', () => {
  vi.useFakeTimers();
  const drawer = popover('<div data-drawer-scroll-body><input /></div>');
  const body = drawer.querySelector<HTMLElement>('[data-drawer-scroll-body]');
  const input = drawer.querySelector('input');
  if (!body || !input) throw new Error('Drawer field is missing');
  body.scrollTop = 120;
  body.style.scrollPaddingBottom = '100px';
  body.getBoundingClientRect = () => new DOMRect(0, 100, 300, 400);
  input.getBoundingClientRect = () => new DOMRect(0, 400, 200, 24);
  body.scrollTo = vi.fn();
  drawer.addEventListener('focusin', scrollToFocusedInput);
  input.focus({ preventScroll: true });
  vi.advanceTimersByTime(300);
  expect(body.scrollTo).toHaveBeenCalledExactlyOnceWith({
    top: 152,
    behavior: 'smooth',
  });
});
