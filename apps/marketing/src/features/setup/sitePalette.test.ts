import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  applyPalette,
  choosePalette,
  preferredPalette,
  SITE_PALETTE_SCHEME_STORAGE_KEY,
  SITE_PALETTE_STORAGE_KEY,
  sitePalette,
  subscribePaletteScheme,
} from './sitePalette';

const ROUTES = ['/', '/email', '/start', '/docs/switch-to-macro'];

let osDark = true;
let schemeListeners: Array<() => void> = [];

describe('website palette policy', () => {
  beforeEach(() => {
    osDark = true;
    schemeListeners = [];
    document.head.innerHTML = '<meta name="theme-color" content="#000000">';
    delete document.documentElement.dataset.palette;
    delete document.documentElement.dataset.themeLight;
    localStorage.clear();
    history.replaceState(null, '', '/');
    vi.stubGlobal(
      'matchMedia',
      vi.fn((query: string) => ({
        matches: query === '(prefers-color-scheme: dark)' ? osDark : false,
        addEventListener: (_event: string, listener: () => void) => {
          schemeListeners.push(listener);
        },
        removeEventListener: (_event: string, listener: () => void) => {
          schemeListeners = schemeListeners.filter((item) => item !== listener);
        },
      }))
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it.each(ROUTES)(
    'follows a dark OS on %s when the visitor has not chosen',
    (path) => {
      history.replaceState(null, '', path);
      expect(preferredPalette()).toBe('dark');
      applyPalette(preferredPalette());
      expect(document.documentElement.dataset.palette).toBeUndefined();
      expect(document.documentElement.dataset.themeLight).toBe('false');
      expect(document.documentElement.style.colorScheme).toBe('dark');
      expect(
        document
          .querySelector('meta[name="theme-color"]')
          ?.getAttribute('content')
      ).toBe('#000000');
    }
  );

  it.each(ROUTES)('follows a light OS on %s when nothing is stored', (path) => {
    osDark = false;
    history.replaceState(null, '', path);
    expect(preferredPalette()).toBe('cream');
    applyPalette(preferredPalette());
    expect(document.documentElement.dataset.palette).toBe('cream');
    expect(document.documentElement.dataset.themeLight).toBe('true');
    expect(document.documentElement.style.colorScheme).toBe('light');
    expect(document.documentElement.hasAttribute('data-homepage')).toBe(
      path === '/'
    );
    expect(sitePalette()).toBe('cream');
  });

  it.each(ROUTES)(
    'applies a cream choice made under the current OS scheme on %s',
    (path) => {
      history.replaceState(null, '', path);
      localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
      localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'dark');
      expect(preferredPalette()).toBe('cream');
      applyPalette(preferredPalette());
      expect(document.documentElement.dataset.palette).toBe('cream');
      expect(document.documentElement.dataset.themeLight).toBe('true');
      expect(document.documentElement.style.colorScheme).toBe('light');
      expect(document.documentElement.hasAttribute('data-homepage')).toBe(
        path === '/'
      );
      expect(
        document
          .querySelector('meta[name="theme-color"]')
          ?.getAttribute('content')
      ).toBe('#f3efe8');
      expect(sitePalette()).toBe('cream');
    }
  );

  it('keeps cream chosen while the OS scheme is still dark', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'dark');
    expect(preferredPalette()).toBe('cream');
  });

  it('keeps cream chosen under light mode while the OS stays light', () => {
    osDark = false;
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'light');
    expect(preferredPalette()).toBe('cream');
  });

  it('follows a dark OS when cream was chosen under light mode', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'light');
    expect(preferredPalette()).toBe('dark');
  });

  it('follows a dark OS when a stored cream choice has no scheme', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    expect(preferredPalette()).toBe('dark');
  });

  it('lets ?theme= pin a palette over the stored choice and the OS', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'dark');
    history.replaceState(null, '', '/email?theme=dark');
    expect(preferredPalette()).toBe('dark');

    osDark = false;
    history.replaceState(null, '', '/email?theme=cream');
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'dark');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'light');
    expect(preferredPalette()).toBe('cream');
  });

  it('ignores a stored value that is not a palette', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'sepia');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'dark');
    expect(preferredPalette()).toBe('dark');
    osDark = false;
    expect(preferredPalette()).toBe('cream');
  });

  it('ignores a stored scheme that is not dark or light', () => {
    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'sepia');
    expect(preferredPalette()).toBe('dark');
  });

  it('defaults to dark when matchMedia is missing or throws', () => {
    vi.stubGlobal('matchMedia', undefined);
    expect(preferredPalette()).toBe('dark');
    expect(subscribePaletteScheme()).toBeTypeOf('function');

    vi.stubGlobal('matchMedia', () => {
      throw new Error('unavailable');
    });
    expect(preferredPalette()).toBe('dark');
    expect(subscribePaletteScheme()).toBeTypeOf('function');
  });

  it('remembers a choice for the current OS scheme, drops the pin, and applies it', () => {
    history.replaceState(null, '', '/pricing?theme=dark&plan=pro');
    choosePalette('cream');
    expect(localStorage.getItem(SITE_PALETTE_STORAGE_KEY)).toBe('cream');
    expect(localStorage.getItem(SITE_PALETTE_SCHEME_STORAGE_KEY)).toBe('dark');
    expect(location.search).toBe('?plan=pro');
    expect(document.documentElement.dataset.palette).toBe('cream');
    expect(preferredPalette()).toBe('cream');

    osDark = false;
    choosePalette('dark');
    expect(localStorage.getItem(SITE_PALETTE_STORAGE_KEY)).toBe('dark');
    expect(localStorage.getItem(SITE_PALETTE_SCHEME_STORAGE_KEY)).toBe('light');
    expect(document.documentElement.dataset.palette).toBeUndefined();
    expect(sitePalette()).toBe('dark');
    expect(preferredPalette()).toBe('dark');
  });

  it('still switches when storage is blocked', () => {
    const setItem = vi
      .spyOn(Storage.prototype, 'setItem')
      .mockImplementation(() => {
        throw new DOMException('blocked', 'SecurityError');
      });
    choosePalette('cream');
    expect(document.documentElement.dataset.palette).toBe('cream');
    setItem.mockRestore();
  });

  it('follows a live OS change unless ?theme= pins the page', () => {
    history.replaceState(null, '', '/email');
    applyPalette(preferredPalette());
    const stop = subscribePaletteScheme();
    const changed = schemeListeners[0];
    if (!changed) throw new Error('OS scheme listener was not registered');
    expect(document.documentElement.dataset.palette).toBeUndefined();

    osDark = false;
    changed();
    expect(document.documentElement.dataset.palette).toBe('cream');
    expect(sitePalette()).toBe('cream');

    localStorage.setItem(SITE_PALETTE_STORAGE_KEY, 'cream');
    osDark = true;
    changed();
    expect(document.documentElement.dataset.palette).toBeUndefined();
    expect(sitePalette()).toBe('dark');

    localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, 'light');
    osDark = false;
    changed();
    expect(document.documentElement.dataset.palette).toBe('cream');
    osDark = true;
    changed();
    expect(document.documentElement.dataset.palette).toBeUndefined();

    history.replaceState(null, '', '/email?theme=cream');
    osDark = true;
    changed();
    expect(document.documentElement.dataset.palette).toBe('cream');
    expect(sitePalette()).toBe('cream');
    osDark = false;
    changed();
    expect(document.documentElement.dataset.palette).toBe('cream');

    history.replaceState(null, '', '/email?theme=dark');
    osDark = false;
    changed();
    expect(document.documentElement.dataset.palette).toBeUndefined();
    expect(sitePalette()).toBe('dark');

    stop();
    expect(schemeListeners).toHaveLength(0);
  });

  // The inline scripts run before any stylesheet or module, so they carry
  // their own copy of the policy. It must agree with preferredPalette().
  describe.each(['index.html', 'start.html'])('%s first paint', (entry) => {
    const script = readFileSync(entry, 'utf8').match(
      /<script>\s*\/\/ First-paint palette[\s\S]*?<\/script>/
    )?.[0];

    it.each([
      ['/', undefined, undefined, true, 'dark'],
      ['/email', undefined, undefined, true, 'dark'],
      ['/', undefined, undefined, false, 'cream'],
      ['/email', undefined, undefined, false, 'cream'],
      ['/', 'cream', 'light', false, 'cream'],
      ['/', 'cream', 'light', true, 'dark'],
      ['/email', 'cream', undefined, true, 'dark'],
      ['/', 'cream', 'dark', true, 'cream'],
      ['/start?theme=cream', undefined, undefined, true, 'cream'],
      ['/email?theme=dark', 'cream', 'light', false, 'dark'],
      ['/email', 'sepia', 'dark', true, 'dark'],
      ['/email', 'sepia', 'dark', false, 'cream'],
      ['/email', 'cream', 'sepia', true, 'dark'],
    ] as const)(
      'paints %s with stored %s/%s and OS dark=%s as %s',
      (url, stored, storedScheme, dark, expected) => {
        if (!script) throw new Error(`missing first-paint script in ${entry}`);
        osDark = dark;
        history.replaceState(null, '', url);
        if (stored) localStorage.setItem(SITE_PALETTE_STORAGE_KEY, stored);
        if (storedScheme) {
          localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, storedScheme);
        }
        expect(preferredPalette()).toBe(expected);

        new Function(
          'location',
          'document',
          'localStorage',
          'matchMedia',
          script.replace(/<\/?script>/g, '')
        )(location, document, localStorage, matchMedia);
        const light = expected === 'cream';
        expect(document.documentElement.dataset.themeLight).toBe(String(light));
        expect(document.documentElement.style.colorScheme).toBe(
          light ? 'light' : 'dark'
        );
        expect(document.documentElement.dataset.palette).toBe(
          light ? 'cream' : undefined
        );
        expect(
          document
            .querySelector('meta[name="theme-color"]')
            ?.getAttribute('content')
        ).toBe(light ? '#f3efe8' : '#000000');
      }
    );

    it('paints dark when matchMedia throws or is missing', () => {
      if (!script) throw new Error(`missing first-paint script in ${entry}`);
      for (const media of [
        () => {
          throw new Error('unavailable');
        },
        undefined,
      ]) {
        delete document.documentElement.dataset.palette;
        history.replaceState(null, '', '/');
        localStorage.clear();
        new Function(
          'location',
          'document',
          'localStorage',
          'matchMedia',
          script.replace(/<\/?script>/g, '')
        )(location, document, localStorage, media);
        expect(document.documentElement.dataset.themeLight).toBe('false');
        expect(document.documentElement.dataset.palette).toBeUndefined();
        expect(document.documentElement.style.colorScheme).toBe('dark');
      }
    });

    it('reads the same storage keys as the app', () => {
      expect(script).toContain(`'${SITE_PALETTE_STORAGE_KEY}'`);
      expect(script).toContain(`'${SITE_PALETTE_SCHEME_STORAGE_KEY}'`);
    });
  });
});
