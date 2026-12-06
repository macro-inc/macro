/**
 * @vitest-environment jsdom
 */

import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { type OutageFlag, useOutageDismissal } from './outage-dismissal';

const STORAGE_KEY = 'macro:integrations-outage:dismissed';
const ON: OutageFlag = { enabled: true, loading: false, payload: undefined };
const OFF: OutageFlag = { enabled: false, loading: false, payload: undefined };
const LOADING: OutageFlag = {
  enabled: false,
  loading: true,
  payload: undefined,
};

let disposers: (() => void)[] = [];

/** Mounts the dismissal as a fresh page load would, with its flag signal. */
function load(initial: OutageFlag) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const [flag, setFlag] = createSignal(initial);
    return { ...useOutageDismissal(flag, 'outage'), setFlag };
  });
}

beforeEach(() => localStorage.clear());
afterEach(() => {
  for (const dispose of disposers) dispose();
  disposers = [];
});

describe('useOutageDismissal', () => {
  it('shows only while the flag is on', () => {
    const page = load(LOADING);
    expect(page.visible()).toBe(false);
    page.setFlag(ON);
    expect(page.visible()).toBe(true);
    page.setFlag(OFF);
    expect(page.visible()).toBe(false);
  });

  it('keeps a dismissed outage hidden after a reload', () => {
    load(ON).dismiss();
    expect(localStorage.getItem(STORAGE_KEY)).toBe('outage');
    expect(load(LOADING).visible()).toBe(false);
    expect(load(ON).visible()).toBe(false);
  });

  it('shows the next outage once the flag has been seen off', () => {
    load(ON).dismiss();
    const page = load(LOADING);
    page.setFlag(OFF);
    expect(localStorage.getItem(STORAGE_KEY)).toBeNull();
    page.setFlag(ON);
    expect(page.visible()).toBe(true);
  });

  it('shows an outage with a new payload id although an earlier one was dismissed', () => {
    load({ ...ON, payload: 'first' }).dismiss();
    expect(localStorage.getItem(STORAGE_KEY)).toBe('first');
    expect(load({ ...ON, payload: 'second' }).visible()).toBe(true);
    expect(localStorage.getItem(STORAGE_KEY)).toBeNull();
  });

  it('hides every mounted notice when one is dismissed', () => {
    const first = load(ON);
    const second = load(ON);
    first.dismiss();
    expect(first.visible()).toBe(false);
    expect(second.visible()).toBe(false);
  });

  it('follows a dismissal saved in another tab', () => {
    const page = load(ON);
    localStorage.setItem(STORAGE_KEY, 'outage');
    window.dispatchEvent(new StorageEvent('storage', { key: STORAGE_KEY }));
    expect(page.visible()).toBe(false);
  });
});
