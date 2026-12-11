import X from '@icon/system/regular/x.svg';
import { Dialog } from '@kobalte/core/dialog';
import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { handleDemoBooked } from '../../../app/utils/utilCta';
import { sitePalette } from '../../setup/sitePalette';
import { DEMO_REQUEST_PATH } from '../core/navigation';
import { createFrameEscape } from '../primitives/createFrameEscape';
import './demo-booking-dialog.css';

// The framed booking page posts this to the page around it once a guest books.
export const BOOKING_MADE = 'macro:booking-made';

/** Whether the form frame holds a browser error page instead of the app. */
export const wasRefused = (frame: HTMLIFrameElement) => {
  try {
    return !frame.contentWindow?.location.pathname.startsWith('/app/');
  } catch {
    // The error page is cross-origin, so reading its location throws.
    return true;
  }
};

/**
 * Opens the demo form without leaving the site. Its standalone page still
 * opens on modified clicks or before the dialog is ready.
 *
 * The site router claims a plain click on a target-less same-origin link in
 * the bubble phase, before this dialog is mounted, and client-navigates to
 * the form route, which the site does not serve. `_self` is a document load,
 * which that handler leaves alone, the same way signup links opt out. The
 * dialog still opens on the way back up, so a click handler can cancel the
 * click first (the tour page scrolls to its inline booker).
 */
export function DemoBookingDialog() {
  const [open, setOpen] = createSignal(false);
  const [loaded, setLoaded] = createSignal(false);
  const [showingBooking, setShowingBooking] = createSignal(false);
  const compact = () => !showingBooking();
  const colorScheme = () => (sitePalette() === 'cream' ? 'light' : 'dark');
  let opener: HTMLAnchorElement | undefined;
  let closeButton: HTMLButtonElement | undefined;
  let frame: HTMLIFrameElement | undefined;
  let bookingStageObserver: MutationObserver | undefined;
  const frameEscape = createFrameEscape(() => changeOpen(false));
  const releaseBookingStage = () => {
    bookingStageObserver?.disconnect();
    bookingStageObserver = undefined;
  };
  const changeOpen = (value: boolean) => {
    if (!value) {
      frameEscape.release();
      releaseBookingStage();
    }
    setLoaded(false);
    setShowingBooking(false);
    setOpen(value);
  };

  const watchBookingStage = (frame: HTMLIFrameElement) => {
    releaseBookingStage();
    const currentDocument = frame.contentDocument;
    if (!currentDocument?.body) return;

    // The same-origin Form marks its in-place calendar with this section label.
    const update = () =>
      setShowingBooking(
        currentDocument.location?.pathname.startsWith('/app/booking/') ===
          true ||
          currentDocument.querySelector(
            '[data-form-respond] section[aria-label="Book a time"]'
          ) !== null
      );
    bookingStageObserver = new MutationObserver(update);
    bookingStageObserver.observe(currentDocument.body, {
      childList: true,
      subtree: true,
    });
    update();
  };

  onMount(() => {
    const formLink = (event: MouseEvent) => {
      if (!(event.target instanceof Element)) return;
      const link = event.target.closest('a');
      // Compared without the query: analytics scripts append tracking
      // parameters to a link as it is pressed.
      if (!link) return;
      if (
        link.origin === window.location.origin &&
        link.pathname === DEMO_REQUEST_PATH
      )
        return link;
    };
    // Capture runs before the site router, which is registered on bubble.
    const keepDocumentNavigation = (event: MouseEvent) => {
      const link = formLink(event);
      if (!link || link.target) return;
      link.target = '_self';
    };
    const openFromLink = (event: MouseEvent) => {
      if (event.defaultPrevented || event.button !== 0) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)
        return;
      const link = formLink(event);
      if (!link || link.hasAttribute('data-demo-form-direct')) return;
      event.preventDefault();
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
      releaseBookingStage();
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
          classList={{ 'demo-request-dialog': compact() }}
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
            <Dialog.Title classList={{ 'sr-only': compact() }}>
              Request demo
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
                src={DEMO_REQUEST_PATH}
                title="Request a demo"
                class="demo-booking-frame"
                data-site-color-scheme={colorScheme()}
                style={{ 'color-scheme': colorScheme() }}
                onLoad={(event) => {
                  frameEscape.watch(event.currentTarget);
                  setLoaded(true);
                  if (wasRefused(event.currentTarget)) {
                    window.open(DEMO_REQUEST_PATH, '_self');
                    return;
                  }
                  watchBookingStage(event.currentTarget);
                }}
              />
            </Show>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog>
  );
}
