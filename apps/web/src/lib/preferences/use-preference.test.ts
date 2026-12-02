import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { usePreference } from './use-preference';

afterEach(() => {
  localStorage.clear();
});

describe('usePreference', () => {
  it('follows a change another tab on another page writes', () => {
    createRoot((dispose) => {
      const [value] = usePreference('macro:pref:test:sync-tabs', {
        default: true,
        syncTabs: true,
      });
      expect(value()).toBe(true);

      localStorage.setItem('macro:pref:test:sync-tabs', 'false');
      window.dispatchEvent(
        new StorageEvent('storage', {
          key: 'macro:pref:test:sync-tabs',
          newValue: 'false',
          storageArea: localStorage,
          url: 'https://dev.macro.com/app/settings',
        })
      );
      expect(value()).toBe(false);
      dispose();
    });
  });
});
