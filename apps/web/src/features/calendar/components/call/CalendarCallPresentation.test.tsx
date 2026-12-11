import { cleanup, render, screen } from '@solidjs/testing-library';
import { tabbable } from 'tabbable';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { CalendarCallSummary } from './CalendarCallPresentation';

describe('CalendarCallSummary', () => {
  // jsdom lays nothing out, so the tab order would count every control hidden.
  const layout = Object.getOwnPropertyDescriptor(
    Element.prototype,
    'getClientRects'
  );
  beforeEach(() => {
    Object.defineProperty(Element.prototype, 'getClientRects', {
      configurable: true,
      value: () => [new DOMRect(0, 0, 1, 1)],
    });
  });
  afterEach(() => {
    cleanup();
    if (layout)
      Object.defineProperty(Element.prototype, 'getClientRects', layout);
  });

  it('stops Tab once at Join for a call to join, and reads the row as the call', () => {
    const { container } = render(() => (
      <CalendarCallSummary
        choice="google_meet"
        call={{
          kind: 'google_meet',
          url: 'https://meet.google.com/abc-defg-hij',
        }}
        start="2030-01-01T10:00:00Z"
        end="2030-01-01T11:00:00Z"
      />
    ));

    const join = screen.getByRole('button', { name: 'Join meeting' });
    const copy = screen.getByRole('button', { name: 'Copy call link' });
    const row = screen.getByRole('button', {
      name: /meet\.google\.com\/abc-defg-hij/,
    });
    expect(tabbable(container)).toEqual([copy, join]);
    expect(tabbable(container)).not.toContain(row);
  });

  it('keeps an editable row in the Tab order', () => {
    const { container } = render(() => (
      <CalendarCallSummary
        editable
        choice="google_meet"
        call={{
          kind: 'google_meet',
          url: 'https://meet.google.com/abc-defg-hij',
        }}
      />
    ));

    const row = screen.getByRole('button', { name: /Google Meet/ });
    expect(tabbable(container)[0]).toBe(row);
  });
});
