import { t } from '@app/lib/i18n';

let region: HTMLElement | undefined;
let pending: ReturnType<typeof setTimeout> | undefined;

/** Long enough for a screen reader to see the emptied region change. */
const WRITE_DELAY_MS = 100;

/**
 * Tells screen readers a copy landed. Copy controls confirm with a check icon,
 * which is `aria-hidden`, and putting the words inside the control would
 * change its accessible name; so one polite live region outside every control
 * says it. The region is attached empty and written a moment later, since a
 * live region's first content or an unchanged text is not announced, and it
 * carries Kobalte's live-announcer marker so a modal dialog leaves it exposed.
 */
export function announceCopied() {
  if (typeof document === 'undefined') return;
  if (!region?.isConnected) {
    region = document.createElement('div');
    region.setAttribute('role', 'status');
    region.setAttribute('aria-live', 'polite');
    region.dataset.copyAnnouncer = '';
    region.dataset.liveAnnouncer = 'true';
    region.className = 'sr-only';
    document.body.append(region);
  }
  const target = region;
  clearTimeout(pending);
  target.textContent = '';
  pending = setTimeout(() => {
    pending = undefined;
    target.textContent = t('common.copied');
  }, WRITE_DELAY_MS);
}

/** Drops an announcement not yet spoken, when a newer copy failed. */
export function cancelCopiedAnnouncement() {
  clearTimeout(pending);
  pending = undefined;
}
