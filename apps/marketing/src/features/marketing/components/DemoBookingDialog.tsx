import X from '@icon/system/regular/x.svg';
import { Dialog } from '@kobalte/core/dialog';
import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { handleDemoBooked } from '../../../app/utils/utilCta';
import { sitePalette } from '../../setup/sitePalette';
import { DEMO_BOOKING_URL, DEMO_REQUEST_PATH } from '../core/navigation';
import { createFrameEscape } from '../primitives/createFrameEscape';
import './demo-booking-dialog.css';

// The booking page allows framing from its own origin only.
export const BOOKING_PATH = new URL(DEMO_BOOKING_URL).pathname;
// The framed booking page posts this to the page around it once a guest books.
export const BOOKING_MADE = 'macro:booking-made';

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
 * Opens the demo form or calendar without leaving the site. The links still
 * open their own pages on modified clicks or before the dialog is ready.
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
  const [requesting, setRequesting] = createSignal(false);
  const colorScheme = () => {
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
      const isRequest =
        props.requestDemo &&
        link.origin === window.location.origin &&
        link.pathname === DEMO_REQUEST_PATH;
      if (isRequest || link.origin + link.pathname === DEMO_BOOKING_URL)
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
      setRequesting(link.pathname === DEMO_REQUEST_PATH);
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
                src={requesting() ? DEMO_REQUEST_PATH : BOOKING_PATH}
                title={requesting() ? 'Request a demo' : 'Book a demo'}
                class="demo-booking-frame"
                data-site-color-scheme={colorScheme()}
                style={{ 'color-scheme': colorScheme() }}
                onLoad={(event) => {
                  frameEscape.watch(event.currentTarget);
                  setLoaded(true);
                  if (wasRefused(event.currentTarget)) {
                    window.open(
                      requesting() ? DEMO_REQUEST_PATH : DEMO_BOOKING_URL,
                      '_self'
                    );
                  }
                }}
              />
            </Show>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog>
  );
}
