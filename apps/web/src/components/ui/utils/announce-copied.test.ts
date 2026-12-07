/** @vitest-environment jsdom */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { copyFromMenu } from './announce-copied';

vi.mock('@app/lib/i18n', () => ({ t: () => 'Copied' }));

const spoken = () =>
  document.querySelector('[data-copy-announcer]')?.textContent ?? '';

afterEach(() => {
  vi.useRealTimers();
  document.querySelector('[data-copy-announcer]')?.remove();
});

describe('copyFromMenu', () => {
  it('resolves true and says it copied', async () => {
    vi.useFakeTimers();
    await expect(copyFromMenu(async () => true)).resolves.toBe(true);
    await vi.advanceTimersByTimeAsync(100);
    expect(spoken()).toBe('Copied');
  });

  it('counts a helper that returns nothing as copied', async () => {
    await expect(copyFromMenu(() => undefined)).resolves.toBe(true);
  });

  it.each([
    ['returns false', () => false],
    ['throws', () => Promise.reject(new Error('denied'))],
  ])('resolves false and says nothing when the copy %s', async (_, copy) => {
    vi.useFakeTimers();
    await expect(copyFromMenu(copy)).resolves.toBe(false);
    await vi.advanceTimersByTimeAsync(100);
    expect(spoken()).toBe('');
  });

  it('drops a pending announcement when a later copy fails', async () => {
    vi.useFakeTimers();
    await copyFromMenu(() => true);
    await copyFromMenu(() => false);
    await vi.advanceTimersByTimeAsync(100);
    expect(spoken()).toBe('');
  });
});
