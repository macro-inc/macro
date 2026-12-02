import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import { createEmailMessageBody } from '../../email-message/primitives/email-message-body';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { holdOpenSignals } from './open-signals';

const PIXEL = 'https://email.example.test/opens/message-one.gif';
const REMOTE = 'https://images.example.test/banner.png';
const mail = message('one', {
  body_html_sanitized: `<p>Hello</p><img src="${REMOTE}"><img src="${PIXEL}"><img src="cid:photo">`,
  attachments: [{ db_id: 'photo', content_id: 'photo', sfs_id: 'file' }],
});

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    }
  );
});
afterEach(() => vi.unstubAllGlobals());

/** The image URLs a mounted body would ask the browser for. */
const sources = (host: HTMLElement | undefined) =>
  [...(host?.shadowRoot?.querySelectorAll('img') ?? [])]
    .map((image) => image.getAttribute('src'))
    .filter((source) => source !== null);

it('loads no read-receipt pixel and no remote image while the host holds a thread’s open signals, and loads both once released', () => {
  const { dispose, body, setHeld } = createRoot((dispose) => {
    const [held, setHeld] = createSignal(true);
    const contexts = holdOpenSignals(
      held,
      {
        thread: createThreadContext({ thread: () => thread([mail]) }),
        compose: createComposeContext(),
        // The reader owns this copy: opened, it would count as an open.
        rendering: { showReadReceiptPixel: () => true },
      },
      {
        theme: () => ({
          inkL: 0.2,
          inkC: 0,
          inkH: 0,
          panelL: 1,
          accentL: 0.6,
          accentC: 0.1,
          accentH: 50,
        }),
        images: { remote: 'allow' },
        readReceiptPixels: ['https://email.example.test/opens/'],
        resolveImages: async () => {},
      }
    );
    const body = createEmailMessageBody(
      {
        message: mail,
        isPersonal: true,
        isBodyExpanded: () => true,
        setExpandedMessageBody() {},
        setFocusedMessageId() {},
        isFocused: false,
        // As the thread's message row reads it.
        get showReadReceiptPixel() {
          return contexts.context.rendering.showReadReceiptPixel?.(mail);
        },
      },
      contexts.rendering
    );
    return { dispose, body, setHeld };
  });

  try {
    // In view, as a card of the Notifications feed shows it: only the image
    // attached to the mail itself.
    const held = sources(body.host());
    expect(held).not.toContain(PIXEL);
    expect(held).not.toContain(REMOTE);
    expect(held.some((source) => source.startsWith('http'))).toBe(false);
    expect(body.host()?.shadowRoot?.textContent).toContain('Hello');

    // The reader opened it: the same message now loads what it carries.
    setHeld(false);
    expect(sources(body.host())).toEqual(
      expect.arrayContaining([PIXEL, REMOTE])
    );
  } finally {
    dispose();
  }
});

it('leaves a thread no one holds as it was', () => {
  const rendering = {
    theme: () => ({
      inkL: 0,
      inkC: 0,
      inkH: 0,
      panelL: 1,
      accentL: 0,
      accentC: 0,
      accentH: 0,
    }),
    images: {
      remote: 'allow' as const,
      proxyUrl: 'https://proxy.example.test',
    },
    resolveImages: async () => {},
  };
  const showReadReceiptPixel = vi.fn(() => true);
  const contexts = holdOpenSignals(
    () => false,
    {
      thread: createThreadContext({ thread: () => thread([mail]) }),
      compose: createComposeContext(),
      rendering: { showReadReceiptPixel },
    },
    rendering
  );

  expect(contexts.rendering.images).toBe(rendering.images);
  expect(contexts.context.rendering.showReadReceiptPixel?.(mail)).toBe(true);
  expect(showReadReceiptPixel).toHaveBeenCalledWith(mail);
});
