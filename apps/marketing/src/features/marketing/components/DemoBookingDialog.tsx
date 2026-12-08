import X from '@icon/system/regular/x.svg';
import { Dialog } from '@kobalte/core/dialog';
import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { handleDemoBooked } from '../../../app/utils/utilCta';
import { sitePalette } from '../../setup/sitePalette';
import { DEMO_BOOKING_URL, DEMO_REQUEST_URL } from '../core/navigation';
import { createFrameEscape } from '../primitives/createFrameEscape';
import './demo-booking-dialog.css';

// The booking page allows framing from its own origin only.
export const BOOKING_PATH = new URL(DEMO_BOOKING_URL).pathname;
// The framed booking page posts this to the page around it once a guest books.
export const BOOKING_MADE = 'macro:booking-made';

/**
 * A refused frame (booking paths that do not allow framing yet, or an app copy
 * cached before they did) holds a browser error page. Hand the visitor to the
 * booking page itself rather than leave them in front of it.
 */
const leaveIfRefused = (frame: HTMLIFrameElement, destination: string) => {
  if (wasRefused(frame)) window.open(destination, '_self');
};

/** Whether a booking frame holds a browser error page instead of the app. */
export const wasRefused = (frame: HTMLIFrameElement) => {
  try {
    return !frame.contentWindow?.location.pathname.startsWith('/app/');
  } catch {
    // The error page is cross-origin, so reading its location throws.
    return true;
  }
};

/**
 * Books a demo without leaving the page. Demo links stay ordinary links to the
 * booking page: a plain click on any of them opens this dialog, and everything
 * else (a new-tab click, no script) follows the link.
 *
 * The site router claims a plain click on a target-less same-origin link in
 * the bubble phase, before this dialog is mounted, and client-navigates to
 * `/app/book/...`, which the site does not serve. `_self` is a document load,
 * which that handler leaves alone, the same way signup links opt out. The
 * dialog still opens on the way back up, so a click handler can cancel the
 * click first (the tour page scrolls to its inline booker).
 */
export function DemoBookingDialog(props: { requestDemo?: boolean } = {}) {
  const [open, setOpen] = createSignal(false);
  const [loaded, setLoaded] = createSignal(false);
  const [destination, setDestination] = createSignal(DEMO_BOOKING_URL);
  const requesting = () => destination() === DEMO_REQUEST_URL;
  const requestColorScheme = () => {
    if (requesting()) return sitePalette() === 'cream' ? 'light' : 'dark';
  };
  let opener: HTMLAnchorElement | undefined;
  let closeButton: HTMLButtonElement | undefined;
  let frame: HTMLIFrameElement | undefined;
  const frameEscape = createFrameEscape(() => changeOpen(false));
  const changeOpen = (value: boolean) => {
    if (!value) frameEscape.release();
    setLoaded(false);
    setOpen(value);
  };

  onMount(() => {
    const bookingLink = (event: MouseEvent) => {
      if (!(event.target instanceof Element)) return;
      const link = event.target.closest('a');
      // Compared without the query: analytics scripts append tracking
      // parameters to a link as it is pressed.
      if (!link) return;
      const url = link.origin + link.pathname;
      if (
        url !== DEMO_BOOKING_URL &&
        !(props.requestDemo && url === DEMO_REQUEST_URL)
      )
        return;
      return link;
    };
    // Capture runs before the site router, which is registered on bubble.
    const keepDocumentNavigation = (event: MouseEvent) => {
      const link = bookingLink(event);
      if (!link || link.target) return;
      link.target = '_self';
    };
    const openFromLink = (event: MouseEvent) => {
      if (event.defaultPrevented || event.button !== 0) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)
        return;
      const link = bookingLink(event);
      if (!link || link.hasAttribute('data-booking-direct')) return;
      event.preventDefault();
      const url = link.origin + link.pathname;
      setDestination(url);
      opener = link;
      changeOpen(true);
    };
    const reportBooking = (event: MessageEvent) => {
      if (!frame?.contentWindow || event.source !== frame.contentWindow) return;
      if (event.origin !== window.location.origin) return;
      if (event.data?.type === BOOKING_MADE) handleDemoBooked();
    };
    document.addEventListener('click', keepDocumentNavigation, true);
    document.addEventListener('click', openFromLink);
    window.addEventListener('message', reportBooking);
    onCleanup(() => {
      document.removeEventListener('click', keepDocumentNavigation, true);
      document.removeEventListener('click', openFromLink);
      window.removeEventListener('message', reportBooking);
    });
  });

  return (
    <Dialog open={open()} onOpenChange={changeOpen} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="demo-booking-overlay" />
        <Dialog.Content
          class="demo-booking-dialog"
          onOpenAutoFocus={(event) => {
            // The library's search for the first focusable element looks
            // inside the frame, whose document has no body while it loads.
            event.preventDefault();
            closeButton?.focus({ preventScroll: true });
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            opener?.focus({ preventScroll: true });
          }}
        >
          <header class="demo-booking-titlebar">
            <Dialog.Title>
              {requesting() ? 'Request demo' : 'Talk to us'}
            </Dialog.Title>
            <Dialog.CloseButton
              ref={closeButton}
              class="demo-booking-close"
              aria-label="Close"
            >
              <X />
            </Dialog.CloseButton>
          </header>
          <div class="demo-booking-frame-wrap">
            <Show when={!loaded()}>
              <div class="demo-booking-loading" role="status">
                Loading…
              </div>
            </Show>
            <Show when={open()}>
              <iframe
                ref={frame}
                src={new URL(destination()).pathname}
                title={requesting() ? 'Request a demo' : 'Book a demo'}
                class="demo-booking-frame"
                data-site-color-scheme={requestColorScheme()}
                style={{ 'color-scheme': requestColorScheme() }}
                onLoad={(event) => {
                  frameEscape.watch(event.currentTarget);
                  setLoaded(true);
                  leaveIfRefused(event.currentTarget, destination());
                }}
              />
            </Show>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog>
  );
}
