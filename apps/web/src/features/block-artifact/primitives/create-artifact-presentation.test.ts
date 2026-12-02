import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createArtifactPresentation } from './create-artifact-presentation';

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';

/** The browser's full screen, as jsdom has none: one element at a time. */
let fullscreenElement: Element | null = null;

function setFullscreen(element: Element | null) {
  fullscreenElement = element;
  document.dispatchEvent(new Event('fullscreenchange'));
}

/** The element around the frame, holding the frame's iframe. */
function frameHost(refuse = false) {
  const host = document.createElement('div');
  const iframe = document.createElement('iframe');
  host.append(iframe);
  document.body.append(host);
  host.requestFullscreen = vi.fn(async () => {
    if (refuse) throw new TypeError('Permissions check failed');
    setFullscreen(host);
  });
  return { host, iframe };
}

describe('createArtifactPresentation', () => {
  beforeEach(() => {
    Object.defineProperty(document, 'fullscreenEnabled', {
      configurable: true,
      value: true,
    });
    Object.defineProperty(document, 'fullscreenElement', {
      configurable: true,
      get: () => fullscreenElement,
    });
    document.exitFullscreen = vi.fn(async () => setFullscreen(null));
  });
  afterEach(() => {
    fullscreenElement = null;
    document.body.replaceChildren();
  });

  it('presents the frame on request and follows the browser leaving', async () => {
    await createRoot(async (dispose) => {
      const presentation = createArtifactPresentation(() => DOCUMENT);
      const { host, iframe } = frameHost();
      expect(presentation.available()).toBe(false);

      presentation.attach(host);
      expect(presentation.available()).toBe(true);
      presentation.present();
      await vi.waitFor(() => expect(presentation.presenting()).toBe(true));
      expect(document.activeElement).toBe(iframe);

      // Pressed again while presenting: the browser is not asked twice.
      presentation.present();
      expect(host.requestFullscreen).toHaveBeenCalledTimes(1);

      // Esc: the browser leaves on its own.
      setFullscreen(null);
      expect(presentation.presenting()).toBe(false);
      dispose();
    });
  });

  it('stays in the block when the browser refuses', async () => {
    await createRoot(async (dispose) => {
      const presentation = createArtifactPresentation(() => DOCUMENT);
      const { host } = frameHost(true);
      presentation.attach(host);
      presentation.present();
      await vi.waitFor(() => expect(host.requestFullscreen).toHaveBeenCalled());
      expect(presentation.presenting()).toBe(false);
      dispose();
    });
  });

  it('is unavailable where the browser allows no full screen', () => {
    createRoot((dispose) => {
      Object.defineProperty(document, 'fullscreenEnabled', {
        configurable: true,
        value: false,
      });
      const presentation = createArtifactPresentation(() => DOCUMENT);
      const { host } = frameHost();
      presentation.attach(host);
      presentation.present();
      expect(presentation.available()).toBe(false);
      expect(host.requestFullscreen).not.toHaveBeenCalled();
      dispose();
    });
  });

  it('leaves full screen when the block closes while presenting', async () => {
    await createRoot(async (dispose) => {
      const presentation = createArtifactPresentation(() => DOCUMENT);
      const { host } = frameHost();
      presentation.attach(host);
      presentation.present();
      await vi.waitFor(() => expect(presentation.presenting()).toBe(true));
      dispose();
      expect(document.exitFullscreen).toHaveBeenCalledTimes(1);
    });
  });
});
