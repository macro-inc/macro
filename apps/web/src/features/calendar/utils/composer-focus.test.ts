/**
 * @vitest-environment jsdom
 */

import { afterEach, describe, expect, it } from 'vitest';
import {
  findCalendarEventChip,
  isKeyboardActivation,
  resolveComposerReturnFocus,
} from './composer-focus';

afterEach(() => {
  document.body.replaceChildren();
});

describe('isKeyboardActivation', () => {
  it('recognises Enter and Space keydown events from FullCalendar chips', () => {
    expect(
      isKeyboardActivation(new KeyboardEvent('keydown', { key: 'Enter' }))
    ).toBe(true);
    expect(
      isKeyboardActivation(new KeyboardEvent('keydown', { key: ' ' }))
    ).toBe(true);
  });

  it('recognises keyboard-synthesised button clicks with detail 0 and empty pointerType', () => {
    const click = new MouseEvent('click', { detail: 0 });
    expect(isKeyboardActivation(click)).toBe(true);

    Object.defineProperty(click, 'pointerType', { value: '' });
    expect(isKeyboardActivation(click)).toBe(true);
  });

  it('rejects mouse and touch clicks', () => {
    expect(isKeyboardActivation(new MouseEvent('click', { detail: 1 }))).toBe(
      false
    );

    const touchClick = new MouseEvent('click', { detail: 0 });
    Object.defineProperty(touchClick, 'pointerType', { value: 'touch' });
    expect(isKeyboardActivation(touchClick)).toBe(false);

    const mouseClick = new MouseEvent('click', { detail: 0 });
    Object.defineProperty(mouseClick, 'pointerType', { value: 'mouse' });
    expect(isKeyboardActivation(mouseClick)).toBe(false);
  });
});

describe('resolveComposerReturnFocus', () => {
  it('returns the opener element or lazy lookup when connected and enabled', () => {
    const button = document.createElement('button');
    const fallback = document.createElement('div');
    document.body.append(button, fallback);

    expect(resolveComposerReturnFocus(button, fallback)).toBe(button);
    expect(resolveComposerReturnFocus(() => button, fallback)).toBe(button);
  });

  it('falls back when the opener is disconnected, disabled, or inside an inert container', () => {
    const disconnected = document.createElement('button');
    const disabled = document.createElement('button');
    disabled.disabled = true;
    const inertWrapper = document.createElement('div');
    inertWrapper.setAttribute('inert', '');
    const inertButton = document.createElement('button');
    inertWrapper.append(inertButton);
    const fallback = document.createElement('div');
    document.body.append(disabled, inertWrapper, fallback);

    expect(resolveComposerReturnFocus(disconnected, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(disabled, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(inertButton, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(disconnected, undefined)).toBeUndefined();
  });
});

describe('findCalendarEventChip', () => {
  it('finds an active grid chip and skips chips inside inert pages', () => {
    const root = document.createElement('div');
    const inertPage = document.createElement('div');
    inertPage.setAttribute('inert', '');
    const staleChip = document.createElement('a');
    staleChip.dataset.calendarEventId = '["evt-1","2026-12-10T10:00:00Z"]';
    inertPage.append(staleChip);

    const activePage = document.createElement('div');
    const liveChip = document.createElement('a');
    liveChip.dataset.calendarEventId = '["evt-1","2026-12-10T10:00:00Z"]';
    activePage.append(liveChip);

    root.append(inertPage, activePage);
    document.body.append(root);

    expect(
      findCalendarEventChip(root, '["evt-1","2026-12-10T10:00:00Z"]')
    ).toBe(liveChip);
  });

  it('finds an agenda occurrence button when no grid chip matches', () => {
    const root = document.createElement('div');
    const row = document.createElement('div');
    row.dataset.agendaOccurrence = '["evt-2","2026-12-10T14:00:00Z"]';
    const button = document.createElement('button');
    row.append(button);
    root.append(row);
    document.body.append(root);

    expect(
      findCalendarEventChip(root, '["evt-2","2026-12-10T14:00:00Z"]')
    ).toBe(button);
  });
});
