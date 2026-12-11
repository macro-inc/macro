/**
 * @vitest-environment jsdom
 * @vitest-environment-options {"url":"https://macro.com/"}
 */
import { Route, Router } from '@solidjs/router';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import type { ParentProps } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RoutePricing } from '../../../app/routes/RoutePricing';
import { demoHref } from '../../../app/utils/utilCta';
import { DEMO_REQUEST_PATH } from '../core/navigation';
import { DemoBookingDialog } from './DemoBookingDialog';

const analytics = vi.hoisted(() => ({ track: vi.fn(), trackMeta: vi.fn() }));
vi.mock('../../../app/utils/utilAnalytic', () => ({ analytics }));

function renderSite() {
  render(() => (
    <>
      <a href={DEMO_REQUEST_PATH} target="_blank" rel="noreferrer">
        <span>Talk to us</span>
      </a>
      <a href="/pricing">Pricing</a>
      <DemoBookingDialog />
    </>
  ));
  return screen.getByRole('link', { name: 'Talk to us' });
}

/** The site router commits a click's history update in a later microtask. */
async function settleRouter() {
  await Promise.resolve();
  await Promise.resolve();
}

/** Clicks and reports whether the browser would go on to follow the link. */
function followsLink(element: HTMLElement, init?: MouseEventInit) {
  let followed = false;
  const record = (event: Event) => {
    followed = !event.defaultPrevented;
    // JSDOM cannot navigate; the answer is already recorded.
    event.preventDefault();
  };
  window.addEventListener('click', record, { once: true });
  fireEvent.click(element, init);
  return followed;
}

/** Opens the dialog from the link's inner text and returns its frame. */
async function openDialog() {
  const followed = followsLink(screen.getByText('Talk to us'));
  const frame = (await screen.findByTitle(
    'Request a demo'
  )) as HTMLIFrameElement;
  return { frame, followed };
}

/** Stands in for what the browser put in the frame once it finished loading. */
function finishLoading(
  frame: HTMLIFrameElement,
  location: () => { pathname: string }
) {
  Object.defineProperty(frame, 'contentWindow', {
    value: Object.defineProperty({}, 'location', { get: location }),
  });
  fireEvent.load(frame);
}

class IdleObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

/** Pricing mounts observers the site has and this environment does not. */
function stubLayoutObservers() {
  vi.stubGlobal('IntersectionObserver', IdleObserver);
  vi.stubGlobal('ResizeObserver', IdleObserver);
}

function Routed(props: ParentProps) {
  return (
    <Router
      root={(root) => (
        <>
          {root.children}
          <DemoBookingDialog />
        </>
      )}
    >
      {props.children}
    </Router>
  );
}

beforeEach(() => {
  window.history.replaceState(null, '', '/');
  vi.clearAllMocks();
  vi.spyOn(window, 'open').mockImplementation(() => null);
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
  // JSDOM has no default animation-name; presence detection expects `none`.
  const styles = document.createElement('style');
  styles.textContent = '* { animation-name: none; }';
  styles.id = 'test-animation-default';
  document.head.append(styles);
});
afterEach(() => {
  cleanup();
  document.getElementById('test-animation-default')?.remove();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('opens the demo Form in a dialog on the page and returns focus to the link when closed', async () => {
  const link = renderSite();
  expect(document.querySelector('iframe')).toBeNull();

  const { frame, followed } = await openDialog();
  expect(followed).toBe(false);
  expect(screen.getByRole('dialog', { name: 'Request demo' })).toBeTruthy();
  expect(frame.getAttribute('src')).toBe(DEMO_REQUEST_PATH);
  // The frame has no body yet, as while a real one loads; focus still lands.
  expect(frame.contentDocument?.body).toBeNull();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Close' })
    )
  );
  finishLoading(frame, () => ({ pathname: DEMO_REQUEST_PATH }));
  expect(window.open).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole('button', { name: 'Close' }));
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(link));
});

it('opens for a link an analytics script has added tracking parameters to', async () => {
  const link = renderSite() as HTMLAnchorElement;
  link.href = `${DEMO_REQUEST_PATH}?_gl=1*abc`;

  const { frame, followed } = await openDialog();

  expect(followed).toBe(false);
  expect(frame.getAttribute('src')).toBe(DEMO_REQUEST_PATH);
});

it('leaves new-tab clicks and other links to the browser', () => {
  const link = renderSite();

  expect(followsLink(link, { metaKey: true })).toBe(true);
  expect(followsLink(link, { ctrlKey: true })).toBe(true);
  expect(followsLink(link, { button: 1 })).toBe(true);
  expect(followsLink(screen.getByRole('link', { name: 'Pricing' }))).toBe(true);

  expect(screen.queryByRole('dialog')).toBeNull();
});

it('lets both the label and arrow of a direct Form link open the hosted page', () => {
  renderSite();
  render(() => (
    <a
      href={DEMO_REQUEST_PATH}
      target="_blank"
      data-demo-form-direct="true"
      rel="noopener"
    >
      Get migration help <span aria-hidden="true">↗</span>
    </a>
  ));
  expect(
    followsLink(screen.getByRole('link', { name: 'Get migration help' }))
  ).toBe(true);
  expect(followsLink(screen.getByText('↗'))).toBe(true);
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('sends the visitor to the standalone Form when the frame is refused', async () => {
  renderSite();
  const { frame } = await openDialog();

  // A refused frame holds a cross-origin error page, which cannot be read.
  finishLoading(frame, () => {
    throw new DOMException('Blocked a frame', 'SecurityError');
  });

  expect(window.open).toHaveBeenCalledWith(DEMO_REQUEST_PATH, '_self');
});

it('reports a demo booked in the dialog to Meta, and only from its own frame', async () => {
  renderSite();
  const { frame } = await openDialog();
  const booked = (source: Window | null) =>
    window.dispatchEvent(
      new MessageEvent('message', {
        origin: window.location.origin,
        source,
        data: { type: 'macro:booking-made' },
      })
    );

  booked(window);
  expect(analytics.trackMeta).not.toHaveBeenCalled();

  booked(frame.contentWindow);
  expect(analytics.trackMeta).toHaveBeenCalledExactlyOnceWith('Lead', {
    content_name: 'demo_meeting',
    content_category: 'cal_booking',
    value: 100,
    currency: 'USD',
  });
});

it('opens the Form from Talk to sales on /pricing after a client-side navigation', async () => {
  stubLayoutObservers();
  render(() => (
    <Routed>
      <Route path="/" component={() => <a href="/pricing">Pricing</a>} />
      <Route path="/pricing" component={RoutePricing} />
    </Routed>
  ));

  fireEvent.click(screen.getByRole('link', { name: 'Pricing' }));
  const sales = await screen.findAllByRole('link', { name: 'Talk to sales' });
  expect(window.location.pathname).toBe('/pricing');

  expect(followsLink(sales[0], { metaKey: true })).toBe(true);
  expect(screen.queryByRole('dialog')).toBeNull();
  await settleRouter();
  expect(window.location.pathname).toBe('/pricing');

  const followed = followsLink(sales[1]);
  expect(followed).toBe(false);
  expect(
    await screen.findByRole('dialog', { name: 'Request demo' })
  ).toBeTruthy();
  await settleRouter();
  expect(window.location.pathname).toBe('/pricing');
});

it('keeps a demo click a page handler already cancelled', async () => {
  window.history.replaceState(null, '', '/tour');
  let scrolled = false;
  render(() => (
    <Routed>
      <Route
        path="/tour"
        component={() => (
          <a
            href={demoHref()}
            onClick={(event) => {
              if (event.defaultPrevented || event.button !== 0) return;
              if (
                event.metaKey ||
                event.ctrlKey ||
                event.shiftKey ||
                event.altKey
              )
                return;
              event.preventDefault();
              scrolled = true;
            }}
          >
            Book a demo
          </a>
        )}
      />
    </Routed>
  ));

  const followed = followsLink(
    screen.getByRole('link', { name: 'Book a demo' })
  );
  await settleRouter();

  expect(followed).toBe(false);
  expect(scrolled).toBe(true);
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(window.location.pathname).toBe('/tour');
});

it('follows a direct Form link instead of opening the dialog or client-navigating', async () => {
  window.history.replaceState(null, '', '/pricing');
  render(() => (
    <Routed>
      <Route
        path="/pricing"
        component={() => (
          <a href={demoHref()} data-demo-form-direct="true">
            Open the standalone Form
          </a>
        )}
      />
    </Routed>
  ));

  const followed = followsLink(
    screen.getByRole('link', { name: 'Open the standalone Form' })
  );
  await settleRouter();

  expect(followed).toBe(true);
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(window.location.pathname).toBe('/pricing');
});
