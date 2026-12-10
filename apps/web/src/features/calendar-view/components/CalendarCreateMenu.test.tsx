/**
 * @vitest-environment jsdom
 */

import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { Dropdown } from '@ui';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CalendarCreateMenu,
  useCalendarCreateMenuTrigger,
} from './CalendarCreateMenu';

const nativeGetComputedStyle = window.getComputedStyle.bind(window);

class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', ResizeObserverStub);
  vi.stubGlobal('PointerEvent', MouseEvent);
  vi.spyOn(window, 'getComputedStyle').mockImplementation((element, pseudo) => {
    const styles = nativeGetComputedStyle(element, pseudo);
    return new Proxy(styles, {
      get(target, prop, receiver) {
        if (prop === 'animationName') return 'none';
        if (prop === 'transitionDuration') return '0s';
        const value = Reflect.get(target, prop, receiver);
        return typeof value === 'function' ? value.bind(target) : value;
      },
    });
  });
});

afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('CalendarCreateMenu focus handoff', () => {
  it('provides the New trigger button instead of the unmounting menu item', async () => {
    let capturedResolver: (() => HTMLElement | undefined) | undefined;

    function TestCreateItem() {
      const trigger = useCalendarCreateMenuTrigger();
      return (
        <Dropdown.Item
          closeOnSelect
          onSelect={() => {
            capturedResolver = trigger;
          }}
        >
          Event
        </Dropdown.Item>
      );
    }

    render(() => (
      <CalendarCreateMenu presentation="toolbar" restoreFocus={false}>
        <TestCreateItem />
      </CalendarCreateMenu>
    ));

    const newButton = screen.getByRole('button', {
      name: 'New event, call, or booking link',
    });
    newButton.focus();
    fireEvent.keyDown(newButton, { key: 'Enter' });

    const eventItem = await screen.findByRole('menuitem', { name: 'Event' });
    eventItem.focus();
    fireEvent.keyDown(eventItem, { key: 'Enter' });

    expect(capturedResolver).toBeTypeOf('function');
    await vi.waitFor(() => expect(eventItem.isConnected).toBe(false));
    expect(capturedResolver?.()).toBe(newButton);
    expect(newButton.isConnected).toBe(true);
  });
});
