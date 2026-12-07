import { isTauri } from '@core/util/platform';

/**
 * Open a blank tab during the click so a later OAuth assign is not blocked.
 * The tab is cut off from this one, so the pages it goes on to (a vendor's
 * consent) can never navigate Macro; this tab can still assign its first
 * page, read `closed` and close it.
 */
export function reserveOauthPopup(): Window | null {
  if (isTauri()) return null;
  const popup = window.open('about:blank', '_blank');
  if (popup) popup.opener = null;
  return popup;
}
