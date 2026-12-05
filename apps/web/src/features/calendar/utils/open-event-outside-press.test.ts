// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  classifyOpenEventOutsidePress,
  closeMenuWithoutCreatingEvent,
  consumeSuppressedCalendarDateSelection,
  handleOpenEventOutsidePress,
} from './open-event-outside-press';

// This jsdom build has no PointerEvent. The handler identifies primary
// presses with `instanceof PointerEvent`, so the stand-in has to be global.
if (typeof globalThis.PointerEvent === 'undefined') {
  class PointerEventPolyfill extends MouseEvent {
    pointerType: string;
    constructor(
      type: string,
      init: MouseEventInit & { pointerType?: string } = {}
    ) {
      super(type, init);
      this.pointerType = init.pointerType ?? 'mouse';
    }
  }
  globalThis.PointerEvent =
    PointerEventPolyfill as unknown as typeof PointerEvent;
}

function mountGrid() {
  document.body.innerHTML = `
    <div class="calendar-view">
      <div class="fc">
        <div id="slot" class="fc-timegrid-slot-lane"></div>
        <a id="event" class="fc-event"><span id="event-label">Standup</span></a>
        <div id="background" class="fc-bg-event fc-event"></div>
        <a id="nav" data-navlink></a>
        <a id="more-link" class="fc-more-link">+2 more</a>
        <div id="more" class="fc-popover"></div>
        <button id="event-target" data-calendar-event-target-navigation></button>
      </div>
    </div>
    <div class="fc">
      <div id="foreign-slot" class="fc-timegrid-slot-lane"></div>
    </div>
    <button id="outside" type="button">Sidebar</button>
  `;
}

function dispatchedPress(
  target: Element,
  init: PointerEventInit = { button: 0, pointerType: 'mouse' }
) {
  let action: ReturnType<typeof classifyOpenEventOutsidePress> | undefined;
  let outsidePrevented = false;
  let pointerPrevented = false;
  const listener = (event: Event) => {
    action = classifyOpenEventOutsidePress(event);
    const originalPreventDefault = event.preventDefault.bind(event);
    event.preventDefault = () => {
      pointerPrevented = true;
      originalPreventDefault();
    };
    handleOpenEventOutsidePress({
      preventDefault: () => {
        outsidePrevented = true;
      },
      detail: { originalEvent: event },
    });
  };
  target.addEventListener('pointerdown', listener);
  target.dispatchEvent(
    new PointerEvent('pointerdown', {
      bubbles: true,
      cancelable: true,
      ...init,
    })
  );
  target.removeEventListener('pointerdown', listener);
  return { action, outsidePrevented, pointerPrevented };
}

function menuPress(
  target: Element,
  init: PointerEventInit = { button: 0, pointerType: 'mouse' }
) {
  let outsidePrevented = false;
  let pointerPrevented = false;
  const listener = (event: Event) => {
    const originalPreventDefault = event.preventDefault.bind(event);
    event.preventDefault = () => {
      pointerPrevented = true;
      originalPreventDefault();
    };
    closeMenuWithoutCreatingEvent({
      preventDefault: () => {
        outsidePrevented = true;
      },
      detail: { originalEvent: event },
    });
  };
  target.addEventListener('pointerdown', listener);
  target.dispatchEvent(
    new PointerEvent('pointerdown', {
      bubbles: true,
      cancelable: true,
      ...init,
    })
  );
  target.removeEventListener('pointerdown', listener);
  return { outsidePrevented, pointerPrevented };
}

function element(id: string) {
  const found = document.getElementById(id);
  if (!found) throw new Error(`missing ${id}`);
  return found;
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  document.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
  vi.runOnlyPendingTimers();
  vi.useRealTimers();
  consumeSuppressedCalendarDateSelection();
  document.body.innerHTML = '';
});

describe('open event outside press', () => {
  it('handles a mouse press when the environment has no PointerEvent constructor', () => {
    mountGrid();
    const press = new MouseEvent('mousedown', { button: 0 });
    Object.defineProperty(press, 'target', { value: element('slot') });
    vi.stubGlobal('PointerEvent', undefined);
    try {
      expect(classifyOpenEventOutsidePress(press)).toBe('close');
      expect(consumeSuppressedCalendarDateSelection()).toBe(false);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('closes event details on an empty grid press without starting a new event', () => {
    mountGrid();
    const slot = document.getElementById('slot');
    if (!slot) throw new Error('missing slot');

    const result = dispatchedPress(slot);

    expect(result.action).toBe('close-without-creating');
    expect(result.outsidePrevented).toBe(false);
    expect(result.pointerPrevented).toBe(true);
    expect(consumeSuppressedCalendarDateSelection()).toBe(true);
    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });

  it('keeps the details open when the press is another event or an event target', () => {
    mountGrid();
    for (const id of ['event', 'event-label', 'background', 'event-target']) {
      const target = document.getElementById(id);
      if (!target) throw new Error(`missing ${id}`);
      const result = dispatchedPress(target);
      expect(result.action, id).toBe('keep-open');
      expect(result.outsidePrevented, id).toBe(true);
      expect(result.pointerPrevented, id).toBe(false);
      expect(consumeSuppressedCalendarDateSelection(), id).toBe(false);
    }
  });

  it('still closes for presses that do not create an event', () => {
    mountGrid();
    for (const id of ['nav', 'more', 'foreign-slot', 'outside']) {
      const target = document.getElementById(id);
      if (!target) throw new Error(`missing ${id}`);
      const result = dispatchedPress(target);
      expect(result.action, id).toBe('close');
      expect(result.outsidePrevented, id).toBe(false);
      expect(result.pointerPrevented, id).toBe(false);
    }
  });

  it('does not cancel a touch or secondary press on empty grid time', () => {
    mountGrid();
    const slot = document.getElementById('slot');
    if (!slot) throw new Error('missing slot');

    expect(
      dispatchedPress(slot, { button: 0, pointerType: 'touch' }).action
    ).toBe('close');
    expect(
      dispatchedPress(slot, { button: 2, pointerType: 'mouse' }).action
    ).toBe('close');
    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });

  it('suppresses only the selection reported by the dismissing gesture', () => {
    vi.useFakeTimers();
    mountGrid();
    const slot = document.getElementById('slot');
    if (!slot) throw new Error('missing slot');
    dispatchedPress(slot);

    document.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
    // mouseup, where FullCalendar reports the selection, follows pointerup.
    expect(consumeSuppressedCalendarDateSelection()).toBe(true);

    vi.runAllTimers();
    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });

  it('drops the suppression when the gesture ends without a selection', () => {
    vi.useFakeTimers();
    mountGrid();
    const slot = document.getElementById('slot');
    if (!slot) throw new Error('missing slot');
    dispatchedPress(slot);

    document.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
    vi.runAllTimers();

    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });

  it('lets the next press select before the dismissal timer runs', () => {
    mountGrid();
    const slot = element('slot');
    menuPress(slot);
    slot.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));

    slot.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });
});

describe('menu outside press', () => {
  it('closes the menu on an empty grid press without starting a new event', () => {
    mountGrid();
    for (const id of ['slot', 'background']) {
      const result = menuPress(element(id));

      expect(result.outsidePrevented, id).toBe(false);
      expect(result.pointerPrevented, id).toBe(true);
      expect(consumeSuppressedCalendarDateSelection(), id).toBe(true);
    }
  });

  it('leaves every other press to close the menu as usual', () => {
    mountGrid();
    for (const id of [
      'event',
      'event-label',
      'nav',
      'more-link',
      'more',
      'foreign-slot',
      'outside',
    ]) {
      const result = menuPress(element(id));
      expect(result.outsidePrevented, id).toBe(false);
      expect(result.pointerPrevented, id).toBe(false);
      expect(consumeSuppressedCalendarDateSelection(), id).toBe(false);
    }
  });

  it('does not cancel a touch or secondary press on empty grid time', () => {
    mountGrid();
    const slot = element('slot');

    expect(
      menuPress(slot, { button: 0, pointerType: 'touch' }).pointerPrevented
    ).toBe(false);
    expect(
      menuPress(slot, { button: 2, pointerType: 'mouse' }).pointerPrevented
    ).toBe(false);
    expect(consumeSuppressedCalendarDateSelection()).toBe(false);
  });
});
