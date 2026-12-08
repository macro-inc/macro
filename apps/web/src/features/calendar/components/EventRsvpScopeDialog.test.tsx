/**
 * @vitest-environment jsdom
 */

import type { CalendarRsvpScope } from '@service-email/client';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EventRsvpScopeDialog } from './EventRsvpScopeDialog';

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('scrollTo', vi.fn());
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('EventRsvpScopeDialog', () => {
  it.each([
    ['this_event', 'This event'],
    ['all', 'All events'],
  ] as const)(
    'opens with focus on the selected %s scope option rather than the close button',
    (initialScope, expectedLabel) => {
      const [open, setOpen] = createSignal(false);
      const [scope, setScope] = createSignal<CalendarRsvpScope>(initialScope);

      render(() => (
        <EventRsvpScopeDialog
          open={open()}
          scope={scope()}
          onScopeChange={setScope}
          onClose={() => setOpen(false)}
          onConfirm={() => {}}
        />
      ));

      setOpen(true);
      vi.runAllTimers();

      const selectedOption = screen.getByRole('radio', { name: expectedLabel });
      const closeButton = screen.getByRole('button', { name: 'Close RSVP' });
      expect(document.activeElement).toBe(selectedOption);
      expect(document.activeElement).not.toBe(closeButton);
    }
  );

  it('confirms the selected scope on Enter from the radio group', () => {
    const [scope, setScope] = createSignal<CalendarRsvpScope>('this_event');
    const onConfirm = vi.fn();
    const onClose = vi.fn();

    render(() => (
      <EventRsvpScopeDialog
        open
        scope={scope()}
        onScopeChange={setScope}
        onClose={onClose}
        onConfirm={onConfirm}
      />
    ));

    vi.runAllTimers();
    const thisEvent = screen.getByRole('radio', { name: 'This event' });
    expect(document.activeElement).toBe(thisEvent);

    const allEvents = screen.getByRole('radio', { name: 'All events' });
    fireEvent.click(allEvents);
    expect(scope()).toBe('all');

    fireEvent.keyDown(allEvents, { key: 'Enter', repeat: true });
    expect(onConfirm).not.toHaveBeenCalled();

    fireEvent.keyDown(allEvents, { key: 'Enter', shiftKey: true });
    expect(onConfirm).not.toHaveBeenCalled();

    fireEvent.keyDown(allEvents, { key: 'Enter' });
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(onClose).not.toHaveBeenCalled();
  });
});
