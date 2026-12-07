import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('@core/util/platform', () => ({ isTauri: () => false }));

import { cutOffPopup, reserveOauthPopup } from './oauth-popup';

describe('reserving an OAuth tab', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('cuts the tab off from this one', () => {
    const tab = { opener: 'the app' as unknown };
    expect(cutOffPopup(tab)).toBe(tab);
    expect(tab.opener).toBeNull();
  });

  it('opens a blank tab, and answers none when the browser blocks it', () => {
    vi.spyOn(window, 'open').mockReturnValue(null);
    expect(reserveOauthPopup()).toBeNull();
    expect(window.open).toHaveBeenCalledWith('about:blank', '_blank');
  });
});
