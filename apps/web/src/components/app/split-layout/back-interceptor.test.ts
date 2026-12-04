import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  splitBackInterceptor,
  useSplitBackInterceptor,
} from './back-interceptor';

function claimBack(fn: () => boolean) {
  return createRoot((dispose) => {
    useSplitBackInterceptor(fn);
    return dispose;
  });
}

describe('useSplitBackInterceptor', () => {
  it('returns Back to the sheet when a thread opened over it closes', () => {
    const sheet = () => true;
    const thread = () => true;
    const releaseSheet = claimBack(sheet);
    const releaseThread = claimBack(thread);
    expect(splitBackInterceptor()).toBe(thread);

    releaseThread();
    expect(splitBackInterceptor()).toBe(sheet);

    releaseSheet();
    expect(splitBackInterceptor()).toBeNull();
  });

  it('keeps a later claim when an earlier claimant goes away', () => {
    const thread = () => true;
    const sheet = () => true;
    const releaseThread = claimBack(thread);
    const releaseSheet = claimBack(sheet);

    releaseThread();
    expect(splitBackInterceptor()).toBe(sheet);

    releaseSheet();
    expect(splitBackInterceptor()).toBeNull();
  });
});
