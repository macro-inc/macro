import type { ResourceLifetime } from '@macro-inc/email-renderer/browser';
import { describe, expect, it, vi } from 'vitest';
import type { EmailAttachment } from '../core/email-message';
import { openInlineImages } from './open-inline-images';

const photo: EmailAttachment = {
  db_id: 'photo',
  content_id: '<photo@sender>',
  filename: 'client-photo.png',
  mime_type: 'image/png',
  sfs_id: 'photo-file',
};
const banner: EmailAttachment = {
  db_id: 'banner',
  content_id: '<banner@sender>',
  filename: 'banner.png',
  mime_type: 'image/png',
};

function lifetime() {
  const cleanups: (() => void)[] = [];
  const value: ResourceLifetime = {
    signal: new AbortController().signal,
    onDispose: (cleanup) => cleanups.push(cleanup),
  };
  return { value, dispose: () => cleanups.splice(0).forEach((fn) => fn()) };
}

function body(html: string) {
  const host = document.createElement('div');
  document.body.append(host);
  const root = host.attachShadow({ mode: 'open' });
  const content = document.createElement('div');
  content.innerHTML = html;
  root.append(content);
  const image = (alt: string) =>
    root.querySelector<HTMLImageElement>(`img[alt="${alt}"]`)!;
  return { root, image };
}

function press(image: HTMLImageElement, key: string, repeat = false) {
  const { host } = image.getRootNode() as ShadowRoot;
  const reachedHost = vi.fn();
  host.addEventListener('keydown', reachedHost);
  const event = new KeyboardEvent('keydown', {
    key,
    repeat,
    bubbles: true,
    cancelable: true,
    composed: true,
  });
  image.dispatchEvent(event);
  host.removeEventListener('keydown', reachedHost);
  return { event, reachedHost };
}

describe('openInlineImages', () => {
  it('opens an image the body shows from an attachment, like its chip', () => {
    const { root, image } = body(
      '<p>See below</p><img alt="photo" src="cid:photo@sender">'
    );
    const open = vi.fn(() => undefined);
    openInlineImages(root, [photo, banner], open, lifetime().value);

    const shown = image('photo');
    expect(shown.getAttribute('role')).toBe('button');
    expect(shown.tabIndex).toBe(0);
    expect(shown.getAttribute('aria-label')).toContain('client-photo.png');

    shown.click();
    expect(open).toHaveBeenCalledExactlyOnceWith(photo, shown);
  });

  it('opens on Enter and Space without the keys reaching the thread', () => {
    const { root, image } = body('<img alt="photo" src="cid:photo@sender">');
    const open = vi.fn(() => undefined);
    openInlineImages(root, [photo], open, lifetime().value);

    for (const key of ['Enter', ' ']) {
      const { event, reachedHost } = press(image('photo'), key);
      expect(event.defaultPrevented).toBe(true);
      expect(reachedHost).not.toHaveBeenCalled();
    }
    press(image('photo'), 'Enter', true);
    const other = press(image('photo'), 'a');
    expect(other.event.defaultPrevented).toBe(false);
    expect(other.reachedHost).toHaveBeenCalled();
    expect(open).toHaveBeenCalledTimes(2);
  });

  it('leaves linked, mapped, unknown and remote images alone', () => {
    const { root, image } = body(
      [
        '<a href="https://example.com"><img alt="linked" src="cid:banner@sender"></a>',
        '<img alt="mapped" src="cid:banner@sender" usemap="#areas">',
        '<img alt="unknown" src="cid:other@sender">',
        '<img alt="remote" src="https://example.com/logo.png">',
        '<a name="top"><img alt="anchored" src="cid:photo@sender"></a>',
      ].join('')
    );
    const open = vi.fn(() => undefined);
    openInlineImages(root, [photo, banner], open, lifetime().value);
    // jsdom can't follow the link a click on the linked image would open.
    root.addEventListener('click', (event) => event.preventDefault(), {
      capture: true,
    });

    for (const alt of ['linked', 'mapped', 'unknown', 'remote']) {
      const left = image(alt);
      expect(left.hasAttribute('role')).toBe(false);
      expect(left.hasAttribute('tabindex')).toBe(false);
      left.click();
      expect(press(left, 'Enter').event.defaultPrevented).toBe(false);
    }
    expect(open).not.toHaveBeenCalled();
    image('anchored').click();
    expect(open).toHaveBeenCalledExactlyOnceWith(photo, image('anchored'));
  });

  it('shows the image busy until its viewer opens', async () => {
    const { root, image } = body('<img alt="photo" src="cid:photo@sender">');
    const { promise, resolve } = Promise.withResolvers<void>();
    openInlineImages(root, [photo], () => promise, lifetime().value);

    image('photo').click();
    expect(image('photo').getAttribute('aria-busy')).toBe('true');
    resolve();
    await vi.waitFor(() =>
      expect(image('photo').hasAttribute('aria-busy')).toBe(false)
    );
  });

  it('stops opening images once the body is replaced', () => {
    const { root, image } = body('<img alt="photo" src="cid:photo@sender">');
    const open = vi.fn(() => undefined);
    const images = lifetime();
    openInlineImages(root, [photo], open, images.value);
    images.dispose();

    image('photo').click();
    press(image('photo'), 'Enter');
    expect(open).not.toHaveBeenCalled();
  });
});
