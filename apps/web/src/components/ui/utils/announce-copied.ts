let region: HTMLElement | undefined;
let alternate = false;

/**
 * Tells screen readers a copy landed. Copy controls confirm with a check icon,
 * which is `aria-hidden`, and putting the words inside the control would
 * change its accessible name; so one polite live region outside every control
 * says it.
 */
export function announceCopied(message = 'Copied') {
  if (typeof document === 'undefined') return;
  if (!region?.isConnected) {
    region = document.createElement('div');
    region.setAttribute('role', 'status');
    region.setAttribute('aria-live', 'polite');
    region.dataset.copyAnnouncer = '';
    region.className = 'sr-only';
    document.body.append(region);
  }
  // A repeated copy must change the text, or it is not announced again.
  alternate = !alternate;
  region.textContent = alternate ? message : `${message} `;
}
