import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('@core/util/platform', () => ({ isTauri: () => false }));

import { reserveOauthPopup } from './oauth-popup';

describe('reserveOauthPopup', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('cuts the tab off from this one', () => {
    const tab = { opener: window as Window | null };
    vi.spyOn(window, 'open').mockReturnValue(tab as unknown as Window);
    expect(reserveOauthPopup()).toBe(tab);
    expect(window.open).toHaveBeenCalledWith('about:blank', '_blank');
    expect(tab.opener).toBeNull();
  });

  it('answers none when the browser blocks the popup', () => {
    vi.spyOn(window, 'open').mockReturnValue(null);
    expect(reserveOauthPopup()).toBeNull();
  });
});
