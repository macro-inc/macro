import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { FloatRegions } from './float-region-state';
import {
  createScrollDockBehavior,
  createScrollDockState,
  useScrollDock,
} from './scroll-dock';

vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => true }));
afterEach(() => {
  vi.useRealTimers();
});

it('follows the winning pane and releases its detail scope when the detail closes', () => {
  const main = document.createElement('main');
  const detail = document.createElement('section');
  const other = document.createElement('main');
  const [detailActive, setDetailActive] = createSignal(true);
  const removeMain = FloatRegions.registerScope({
    pane: 'first',
    anchor: () => main,
    isActive: () => true,
  });
  const removeDetail = FloatRegions.registerScope({
    pane: 'first',
    anchor: () => detail,
    isActive: detailActive,
  });
  const removeOther = FloatRegions.registerScope({
    pane: 'second',
    anchor: () => other,
    isActive: () => true,
  });
  const contribution = FloatRegions.register({
    region: 'accessory',
    pane: 'first',
    priority: 0,
    isActive: () => true,
  });
  try {
    expect(FloatRegions.anchor('accessory')).toBe(detail);
    setDetailActive(false);
    expect(FloatRegions.anchor('accessory')).toBe(main);
    setDetailActive(true);
    expect(FloatRegions.anchor('accessory')).toBe(detail);
    removeDetail();
    expect(FloatRegions.anchor('accessory')).toBe(main);
  } finally {
    contribution.unregister();
    removeMain();
    removeDetail();
    removeOther();
  }
  expect(FloatRegions.anchor('accessory')).toBeUndefined();
});

it('keeps pane chrome scoped while a global overlay can take over and restore it', () => {
  const pane = document.createElement('main');
  const [overlayActive, setOverlayActive] = createSignal(false);
  const contribution = FloatRegions.register({
    region: 'accessory',
    anchor: () => pane,
    priority: 0,
    isActive: () => true,
  });
  const overlay = FloatRegions.register({
    region: 'accessory',
    priority: 100,
    isActive: overlayActive,
  });
  const dock = FloatRegions.register({
    region: 'dock',
    priority: 0,
    isActive: () => true,
  });
  try {
    expect(FloatRegions.anchor('accessory')).toBe(pane);
    expect(FloatRegions.anchor('dock')).toBeUndefined();
    setOverlayActive(true);
    expect(FloatRegions.anchor('accessory')).toBeUndefined();
    setOverlayActive(false);
    expect(FloatRegions.anchor('accessory')).toBe(pane);
  } finally {
    contribution.unregister();
    overlay.unregister();
    dock.unregister();
  }
});

function scrollDockFixture() {
  const scroller = document.createElement('div');
  scroller.scrollTop = 100;
  const dock = document.createElement('nav');
  const focusTarget = document.createElement('button');
  dock.append(focusTarget);
  document.body.append(scroller, dock);
  const [active, setActive] = createSignal(true);
  const [blocked, setBlocked] = createSignal(false);
  const [keyboard, setKeyboard] = createSignal(false);
  const [drawer, setDrawer] = createSignal(false);
  const [programmatic, setProgrammatic] = createSignal(false);
  const [enabled, setEnabled] = createSignal(true);
  const unregisterDrawer = FloatRegions.registerDrawer(drawer);
  let behavior!: ReturnType<typeof createScrollDockBehavior>;
  const disposeHost = createRoot((dispose) => {
    behavior = createScrollDockBehavior({
      source: FloatRegions.scrollDockSource,
      dock: () => dock,
      enabled,
      drawerOpen: FloatRegions.drawerOpen,
      keyboardOpen: keyboard,
    });
    return dispose;
  });
  let handle!: ReturnType<typeof useScrollDock>;
  const disposeView = createRoot((dispose) => {
    handle = useScrollDock(() => scroller, { active, blocked, programmatic });
    return dispose;
  });
  const scroll = (top: number) => {
    scroller.scrollTop = top;
    scroller.dispatchEvent(new Event('scroll'));
  };
  return {
    behavior,
    handle,
    focusTarget,
    scroller,
    setActive,
    setEnabled,
    setBlocked,
    setKeyboard,
    setDrawer,
    setProgrammatic,
    disposeView,
    scroll,
    wheel: (top: number, deltaY: number, ctrlKey = false) => {
      scroller.dispatchEvent(new WheelEvent('wheel', { deltaY, ctrlKey }));
      scroll(top);
    },
    key: (
      top: number,
      key: string,
      target: HTMLElement = scroller,
      prevented = false
    ) => {
      const event = new KeyboardEvent('keydown', {
        key,
        bubbles: true,
        cancelable: true,
      });
      if (prevented) event.preventDefault();
      target.dispatchEvent(event);
      scroll(top);
    },
    dispose: () => {
      disposeView();
      disposeHost();
      unregisterDrawer();
      scroller.remove();
      dock.remove();
    },
  };
}

it('uses a cumulative intent threshold without changing visibility for opposite momentum jitter', () => {
  const state = createScrollDockState();
  state.rebase(100);
  state.scroll({ top: 107, user: true, direction: 'down' });
  state.scroll({ top: 111, user: true, direction: 'down' });
  expect(state.hidden()).toBe(false);
  state.scroll({ top: 113, user: true, direction: 'down' });
  expect(state.hidden()).toBe(true);
  state.scroll({ top: 107, user: true, direction: 'up' });
  state.scroll({ top: 108, user: true, direction: 'up' });
  expect(state.hidden()).toBe(true);
  state.scroll({ top: 99, user: true, direction: 'up' });
  expect(state.hidden()).toBe(false);
});

it('ignores programmatic jumps even during a recent real scroll and resumes on fresh input', () => {
  const fixture = scrollDockFixture();
  try {
    fixture.scroll(400);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.wheel(420, 20);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.handle.suppressProgrammaticScroll();
    fixture.scroll(200);
    fixture.scroll(170);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.wheel(150, -20);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.setProgrammatic(true);
    fixture.wheel(500, 350);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.setProgrammatic(false);
  } finally {
    fixture.dispose();
  }
});

it('extends real wheel intent through momentum but does not invent an interaction after it expires', () => {
  vi.useFakeTimers();
  const fixture = scrollDockFixture();
  try {
    fixture.wheel(108, 8);
    vi.advanceTimersByTime(250);
    fixture.scroll(115);
    expect(fixture.behavior.hidden()).toBe(true);
    vi.advanceTimersByTime(350);
    fixture.scroll(80);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.wheel(60, -20);
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    fixture.dispose();
  }
});

it.each([
  'top',
  'deactivate',
  'unmount',
  'drawer',
  'keyboard',
  'blocked',
  'focus',
])('reveals the dock for %s and drops stale user intent', (reason) => {
  const fixture = scrollDockFixture();
  try {
    fixture.wheel(130, 30);
    expect(fixture.behavior.hidden()).toBe(true);
    if (reason === 'top') fixture.scroll(0);
    if (reason === 'deactivate') fixture.setActive(false);
    if (reason === 'unmount') fixture.disposeView();
    if (reason === 'drawer') fixture.setDrawer(true);
    if (reason === 'keyboard') fixture.setKeyboard(true);
    if (reason === 'blocked') fixture.setBlocked(true);
    if (reason === 'focus') fixture.focusTarget.focus();
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.scroll(170);
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    fixture.dispose();
  }
});

it('resets visibility when another opted-in view becomes the active owner', () => {
  const fixture = scrollDockFixture();
  const other = document.createElement('div');
  other.scrollTop = 500;
  let disposeOther: (() => void) | undefined;
  try {
    fixture.wheel(130, 30);
    expect(fixture.behavior.hidden()).toBe(true);
    disposeOther = createRoot((dispose) => {
      useScrollDock(() => other);
      return dispose;
    });
    expect(fixture.behavior.hidden()).toBe(false);
    disposeOther();
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    disposeOther?.();
    fixture.dispose();
  }
});

it('does not turn zoom movement or a disabled side dock into scroll intent', () => {
  const fixture = scrollDockFixture();
  try {
    fixture.wheel(130, 30);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.wheel(60, -70, true);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.setEnabled(false);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.wheel(300, 240);
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    fixture.dispose();
  }
});

it('counts native page keys on a focused button but ignores activation and editor movement', () => {
  const fixture = scrollDockFixture();
  const button = document.createElement('button');
  const input = document.createElement('textarea');
  fixture.scroller.append(button, input);
  try {
    button.focus();
    fixture.key(130, 'ArrowDown', button);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.key(100, 'PageUp', button);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.wheel(130, 30);
    fixture.key(400, ' ', button);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.key(370, 'PageUp', button);
    expect(fixture.behavior.hidden()).toBe(false);
    input.focus();
    fixture.key(500, 'ArrowDown', input);
    expect(fixture.behavior.hidden()).toBe(false);
    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    const select = document.createElement('select');
    const link = document.createElement('a');
    link.href = '#target';
    fixture.scroller.append(checkbox, select, link);
    fixture.wheel(530, 30);
    fixture.key(800, ' ', checkbox);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.key(770, 'PageUp', button);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.key(900, 'ArrowDown', select);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.wheel(930, 30);
    fixture.key(600, 'Enter', link);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.key(570, 'PageUp', button);
    expect(fixture.behavior.hidden()).toBe(false);
    fixture.key(1000, 'ArrowDown', button, true);
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    fixture.dispose();
  }
});

it.each([
  ['contenteditable', 'true'],
  ['contenteditable', ''],
  ['contenteditable', 'plaintext-only'],
  ['data-keyboard-input', ''],
  ['role', 'textbox'],
])(
  'ignores caret-driven scrolling from a child of %s=%s',
  (attribute, value) => {
    const fixture = scrollDockFixture();
    const editor = document.createElement('div');
    editor.setAttribute(attribute, value);
    const child = document.createElement('span');
    child.tabIndex = 0;
    editor.append(child);
    const button = document.createElement('button');
    fixture.scroller.append(editor, button);
    try {
      fixture.wheel(130, 30);
      child.focus();
      fixture.key(90, 'ArrowUp', child);
      expect(fixture.behavior.hidden()).toBe(true);
      button.focus();
      fixture.key(60, 'PageUp', button);
      expect(fixture.behavior.hidden()).toBe(false);
      child.focus();
      fixture.key(300, 'ArrowDown', child);
      expect(fixture.behavior.hidden()).toBe(false);
    } finally {
      fixture.dispose();
    }
  }
);

it('keeps native page keys within a noneditable region of an editor', () => {
  const fixture = scrollDockFixture();
  const editor = document.createElement('div');
  editor.setAttribute('contenteditable', 'true');
  const region = document.createElement('div');
  region.setAttribute('contenteditable', 'false');
  const child = document.createElement('button');
  region.append(child);
  editor.append(region);
  fixture.scroller.append(editor);
  try {
    child.focus();
    fixture.key(130, 'ArrowDown', child);
    expect(fixture.behavior.hidden()).toBe(true);
    fixture.key(100, 'PageUp', child);
    expect(fixture.behavior.hidden()).toBe(false);
  } finally {
    fixture.dispose();
  }
});
