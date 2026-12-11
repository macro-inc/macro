/**
 * @vitest-environment jsdom
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useFocusLock } from './createControlledOpenSignal';

describe('useFocusLock', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    document.body.replaceChildren();
  });

  const button = (name: string) => {
    const element = document.createElement('button');
    element.id = name;
    document.body.append(element);
    return element;
  };

  it('returns focus to the element focused when it was taken', async () => {
    const opener = button('open');
    opener.focus();
    const lock = useFocusLock('popover');
    lock.acquire();
    button('inside').focus();

    lock.release();
    await vi.runAllTimersAsync();

    expect(document.activeElement).toBe(opener);
  });

  it('returns focus to the named target once the opener has gone', async () => {
    const day = button('day');
    const create = button('create');
    create.focus();
    const lock = useFocusLock('popover');
    lock.acquire();
    create.remove();

    lock.release(true, () => day);
    await vi.runAllTimersAsync();

    expect(document.activeElement).toBe(day);
  });
});
