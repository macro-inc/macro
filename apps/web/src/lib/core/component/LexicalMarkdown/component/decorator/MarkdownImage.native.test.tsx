/**
 * @vitest-environment jsdom
 */

import { render, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mediaPlugin = vi.hoisted(() => ({
  $upgradeDSSMediaUrl: vi.fn(),
  getMediaUrl: vi.fn(),
  ON_MEDIA_COMPONENT_MOUNT_COMMAND: 'ON_MEDIA_COMPONENT_MOUNT_COMMAND',
  UPDATE_MEDIA_SIZE_COMMAND: 'UPDATE_MEDIA_SIZE_COMMAND',
  UPLOAD_MEDIA_FAILURE_COMMAND: 'UPLOAD_MEDIA_FAILURE_COMMAND',
  UPLOAD_MEDIA_START_COMMAND: 'UPLOAD_MEDIA_START_COMMAND',
  UPLOAD_MEDIA_SUCCESS_COMMAND: 'UPLOAD_MEDIA_SUCCESS_COMMAND',
}));
const { fetchImage, lightbox } = vi.hoisted(() => ({
  fetchImage: vi.fn(),
  lightbox: {
    props: undefined as
      | {
          crossOrigin?: string;
          getBlob?: () => Promise<Blob | undefined>;
        }
      | undefined,
  },
}));
vi.mock('../../plugins/media', () => mediaPlugin);
vi.mock('../../plugins', () => mediaPlugin);
vi.mock('@core/component/Lightbox', () => ({
  Lightbox: (props: typeof lightbox.props) => {
    lightbox.props = props;
    return null;
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn() },
}));
// The desktop and mobile apps: the session lives in the native HTTP client's
// cookie jar, which only platformFetch can use.
vi.mock('@core/util/platform', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/util/platform')>()),
  isTauri: () => true,
}));
vi.mock('@core/util/platformFetch', () => ({ platformFetch: fetchImage }));

import { displayImageUrl } from '@core/util/imageProxy';
import { MarkdownImage } from './MarkdownImage';

const SCREENSHOT =
  'https://github.com/macro-inc/macro/raw/e619def1da7ee815b83d68dd676273e23b3eb5a2/11420/before.png';

const unsetMedia = {
  srcType: 'url',
  id: '',
  width: 0,
  height: 0,
  scale: 1,
} as const;

function imageResponse(status = 200) {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers({
      'content-type': status === 200 ? 'image/png' : 'application/json',
    }),
    blob: async () => new Blob(['png'], { type: 'image/png' }),
  };
}

const originalCreate = URL.createObjectURL;
const originalRevoke = URL.revokeObjectURL;

describe('markdown images in the native apps', () => {
  let created: string[];
  let revoked: string[];

  beforeEach(() => {
    created = [];
    revoked = [];
    let next = 0;
    URL.createObjectURL = () => {
      const url = `blob:test/${++next}`;
      created.push(url);
      return url;
    };
    URL.revokeObjectURL = (url: string) => {
      revoked.push(url);
    };
  });

  afterEach(() => {
    URL.createObjectURL = originalCreate;
    URL.revokeObjectURL = originalRevoke;
    fetchImage.mockReset();
  });

  it('fetches a proxied screenshot with the native session and shows it from a blob', async () => {
    fetchImage.mockResolvedValue(imageResponse());
    const view = render(() => (
      <MarkdownImage {...unsetMedia} key="shot" url={SCREENSHOT} alt="Before" />
    ));
    const image = view.container.querySelector('img')!;

    // Never hands the proxy URL to the webview's own loader, which has no
    // session and gets 401.
    expect(image.getAttribute('src')).toBe('');
    await waitFor(() => expect(image.getAttribute('src')).toBe('blob:test/1'));
    expect(fetchImage).toHaveBeenCalledWith(
      displayImageUrl(SCREENSHOT),
      expect.objectContaining({ signal: expect.any(AbortSignal) })
    );
    expect(image.crossOrigin).toBe('anonymous');

    view.unmount();
    expect(revoked).toEqual(['blob:test/1']);
  });

  it('shows the broken-image state when the proxy refuses the image', async () => {
    fetchImage.mockResolvedValue(imageResponse(401));
    const view = render(() => (
      <MarkdownImage {...unsetMedia} key="shot" url={SCREENSHOT} alt="Before" />
    ));
    await waitFor(() =>
      expect(view.getByText("This image couldn't be loaded")).toBeTruthy()
    );
    expect(created).toEqual([]);
  });

  it('shows its fallback instead of the broken-image state when it has one', async () => {
    fetchImage.mockResolvedValue(imageResponse(404));
    const view = render(() => (
      <MarkdownImage
        {...unsetMedia}
        key="shot"
        url={SCREENSHOT}
        alt="Before"
        errorFallback={() => <a href={SCREENSHOT}>Before</a>}
      />
    ));

    await waitFor(() =>
      expect(view.getByRole('link', { name: 'Before' })).toBeTruthy()
    );
    expect(view.queryByText("This image couldn't be loaded")).toBeNull();
    expect(view.container.querySelector('img')).toBeNull();
  });

  it('loads public CORS media directly, without a native fetch', () => {
    const src = 'https://static.klipy.com/media/example/medium.gif';
    const view = render(() => (
      <MarkdownImage {...unsetMedia} key="gif" url={src} alt="GIF" />
    ));
    expect(view.container.querySelector('img')!.getAttribute('src')).toBe(src);
    expect(fetchImage).not.toHaveBeenCalled();
  });

  it('drops a superseded fetch when the image changes', async () => {
    const first = Promise.withResolvers<ReturnType<typeof imageResponse>>();
    fetchImage
      .mockReturnValueOnce(first.promise)
      .mockResolvedValueOnce(imageResponse());
    const [url, setUrl] = createSignal(SCREENSHOT);
    const view = render(() => (
      <MarkdownImage {...unsetMedia} key="shot" url={url()} alt="Shot" />
    ));
    const image = view.container.querySelector('img')!;

    setUrl(SCREENSHOT.replace('before', 'after'));
    await waitFor(() => expect(image.getAttribute('src')).toBe('blob:test/1'));
    expect(fetchImage.mock.calls[0]![1].signal.aborted).toBe(true);

    first.resolve(imageResponse());
    // Let the superseded fetch run to completion before checking it was dropped.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(created).toEqual(['blob:test/1']);
    expect(image.getAttribute('src')).toBe('blob:test/1');
  });
});

describe('markdown images among text and in links', () => {
  const GIF = 'https://static.klipy.com/media/example/medium.gif';

  // The box sized in the line, around the image's clipping frame.
  function sizedBox(container: HTMLElement, width: number, height: number) {
    loaded(container, width, height);
    return container.querySelector<HTMLElement>('[data-lexical-interactive]')!;
  }

  function loaded(container: HTMLElement, width: number, height: number) {
    const image = container.querySelector('img')!;
    Object.defineProperty(image, 'naturalWidth', { value: width });
    Object.defineProperty(image, 'naturalHeight', { value: height });
    image.dispatchEvent(new Event('load'));
    return image.parentElement!;
  }

  function click(element: HTMLElement) {
    const event = new MouseEvent('click', { bubbles: true, cancelable: true });
    element.dispatchEvent(event);
    return event;
  }

  it('takes its own width in the line, capped to the line, and a block fills up to its width', () => {
    const inline = render(() => (
      <MarkdownImage {...unsetMedia} key="a" url={GIF} alt="A" inline />
    ));
    const inlineBox = sizedBox(inline.container, 1600, 400);
    expect(inlineBox.style.width).toBe('1600px');
    expect(inlineBox.style.maxWidth).toBe('100%');
    expect(inlineBox.className).toContain('inline-grid');

    const block = render(() => (
      <MarkdownImage {...unsetMedia} key="b" url={GIF} alt="B" />
    ));
    const blockBox = sizedBox(block.container, 1600, 400);
    expect(blockBox.style.width).toBe('100%');
    expect(blockBox.style.maxWidth).toBe('1600px');
  });

  it('is an image to assistive tech, named by its alt text when it has one', () => {
    const named = render(() => (
      <MarkdownImage {...unsetMedia} key="a" url={GIF} alt="Harbour map" />
    ));
    loaded(named.container, 400, 200);
    expect(
      within(named.container).getByRole('img', { name: 'Harbour map' })
    ).toBeTruthy();

    // An uploaded picture has no alt text: it is content, not decoration.
    const upload = render(() => (
      <MarkdownImage {...unsetMedia} key="b" url={GIF} alt="" />
    ));
    loaded(upload.container, 400, 200);
    expect(within(upload.container).getByRole('img')).toBeTruthy();
  });

  it('takes at most the width it is capped to, as in a table cell', () => {
    const view = render(() => (
      <MarkdownImage
        {...unsetMedia}
        key="a"
        url={GIF}
        alt="A"
        inline
        maxWidth={350}
      />
    ));
    expect(sizedBox(view.container, 1600, 400).style.width).toBe('350px');
  });

  it('leaves a click inside a link to the link, without opening the viewer', () => {
    let followed: boolean | undefined;
    const view = render(() => (
      <a
        href="https://example.com/target"
        onClick={(event) => {
          // Seen by the link after the image: record, then stay on the page.
          followed = !event.defaultPrevented;
          event.preventDefault();
        }}
      >
        <MarkdownImage
          {...unsetMedia}
          key="a"
          url={GIF}
          alt="A"
          inline
          linked
          openOnClick
        />
      </a>
    ));
    click(loaded(view.container, 400, 200));
    expect(followed).toBe(true);
    expect(document.querySelector('.scrim-glass')).toBeNull();
  });

  it('loads a credentialed source with its cookie, in the viewer and its copy too', async () => {
    fetchImage.mockResolvedValue(imageResponse());
    const src = 'https://api.example.com/pull/1/image?url=shot';
    const errorFallback = vi.fn(() => <a href={GIF}>A</a>);
    const view = render(() => (
      <MarkdownImage
        {...unsetMedia}
        key="a"
        url={GIF}
        alt="A"
        source={{ src, credentials: true }}
        errorFallback={errorFallback}
        openOnClick
      />
    ));
    const box = loaded(view.container, 400, 200);
    const image = box.querySelector('img')!;
    expect(image.getAttribute('src')).toBe(src);
    expect(image.crossOrigin).toBe('use-credentials');
    // The fallback link (and its preview request) is never built for an image
    // that loads.
    expect(errorFallback).not.toHaveBeenCalled();

    click(box);
    await waitFor(() => expect(lightbox.props).toBeDefined());
    expect(lightbox.props?.crossOrigin).toBe('use-credentials');
    await lightbox.props?.getBlob?.();
    expect(fetchImage).toHaveBeenCalledWith(src, { credentials: 'include' });
    view.unmount();
  });

  it('loads a source without credentials anonymously', () => {
    const view = render(() => (
      <MarkdownImage
        {...unsetMedia}
        key="a"
        url={GIF}
        alt="A"
        source={{ src: GIF, credentials: false }}
      />
    ));
    expect(view.container.querySelector('img')!.crossOrigin).toBe('anonymous');
  });

  it('opens the viewer on a click when asked to', async () => {
    const view = render(() => (
      <MarkdownImage {...unsetMedia} key="a" url={GIF} alt="A" openOnClick />
    ));
    const box = loaded(view.container, 400, 200);
    expect(click(box).defaultPrevented).toBe(true);
    await waitFor(() =>
      expect(document.querySelector('.scrim-glass')).not.toBeNull()
    );
    view.unmount();
  });
});
