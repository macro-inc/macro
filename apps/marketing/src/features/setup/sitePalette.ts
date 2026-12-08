import { createSignal } from 'solid-js';
import { isServer } from 'solid-js/web';

/** The website's two palettes: dark, and the cream light theme. */
export type SitePalette = 'cream' | 'dark';

/**
 * Where the visitor's choice is kept. The first-paint scripts in index.html
 * and start.html read the same keys, so keep the three in sync.
 *
 * `macro-site-palette` is the toggle choice. `macro-site-palette-scheme` is
 * the OS scheme (`dark` | `light`) at the moment of that click. A stored
 * palette counts only while that scheme is still the OS scheme.
 */
export const SITE_PALETTE_STORAGE_KEY = 'macro-site-palette';
export const SITE_PALETTE_SCHEME_STORAGE_KEY = 'macro-site-palette-scheme';

const COLOR_SCHEME_QUERY = '(prefers-color-scheme: dark)';

const THEME_COLOR: Record<SitePalette, string> = {
  cream: '#f3efe8',
  dark: '#000000',
};

function isSitePalette(value: string | null): value is SitePalette {
  return value === 'cream' || value === 'dark';
}

/** The palette `?theme=` pins, if any. It wins over the stored choice. */
export function pinnedPalette(): SitePalette | undefined {
  if (isServer) return undefined;
  const theme = new URLSearchParams(window.location.search).get('theme');
  return isSitePalette(theme) ? theme : undefined;
}

/**
 * The OS scheme, re-read on every call. Missing or throwing `matchMedia`
 * falls back to dark (also the prerender default).
 */
function osScheme(): 'dark' | 'light' {
  if (isServer) return 'dark';
  try {
    if (typeof matchMedia !== 'function') return 'dark';
    return matchMedia(COLOR_SCHEME_QUERY).matches ? 'dark' : 'light';
  } catch {
    return 'dark';
  }
}

/**
 * The toggle choice, only when it was made under the scheme the OS has now.
 * A legacy value with no scheme key does not override the OS.
 */
function storedPalette(): SitePalette | undefined {
  try {
    const stored = window.localStorage.getItem(SITE_PALETTE_STORAGE_KEY);
    const scheme = window.localStorage.getItem(SITE_PALETTE_SCHEME_STORAGE_KEY);
    if (!isSitePalette(stored)) return undefined;
    if (scheme !== 'dark' && scheme !== 'light') return undefined;
    if (scheme !== osScheme()) return undefined;
    return stored;
  } catch {
    // Storage can be blocked; the site then follows the OS.
    return undefined;
  }
}

/**
 * `?theme=` wins, then a toggle choice stamped with the current OS scheme,
 * then the OS: dark mode is the dark palette and light mode is cream.
 * Prerender stays dark.
 */
export function preferredPalette(): SitePalette {
  if (isServer) return 'dark';
  return (
    pinnedPalette() ??
    storedPalette() ??
    (osScheme() === 'light' ? 'cream' : 'dark')
  );
}

const [sitePalette, setSitePalette] = createSignal(preferredPalette());

/** The palette in use, for the few components that cannot switch in CSS. */
export { sitePalette };

/** Marks <html> with the palette; every light style keys off these attributes. */
export function applyPalette(
  palette: SitePalette,
  pathname = window.location.pathname
) {
  const root = document.documentElement;
  const light = palette === 'cream';
  root.style.colorScheme = light ? 'light' : 'dark';
  root.toggleAttribute('data-homepage', pathname === '/');
  if (light) root.dataset.palette = 'cream';
  else delete root.dataset.palette;
  root.dataset.themeLight = String(light);
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', THEME_COLOR[palette]);
  setSitePalette(palette);
}

/**
 * Re-applies the palette when the OS scheme changes. The handler re-reads
 * `matchMedia` via `preferredPalette()`; a `?theme=` pin stays in place.
 * Call this from a website entry, not at import: tests import this module
 * before `matchMedia` is stubbed.
 */
export function subscribePaletteScheme(
  onChange: () => void = () => {
    applyPalette(preferredPalette());
  }
): () => void {
  if (isServer) return () => {};
  try {
    if (typeof matchMedia !== 'function') return () => {};
    const query = matchMedia(COLOR_SCHEME_QUERY);
    const listener = () => {
      onChange();
    };
    query.addEventListener('change', listener);
    return () => query.removeEventListener('change', listener);
  } catch {
    return () => {};
  }
}

/** Switches the palette from the theme toggle and remembers the choice. */
export function choosePalette(palette: SitePalette) {
  try {
    window.localStorage.setItem(SITE_PALETTE_STORAGE_KEY, palette);
    window.localStorage.setItem(SITE_PALETTE_SCHEME_STORAGE_KEY, osScheme());
  } catch {
    // Storage can be blocked; the choice then lasts until the page reloads.
  }

  // A `?theme=` pin would otherwise override the choice on the next navigation.
  const url = new URL(window.location.href);
  if (url.searchParams.has('theme')) {
    url.searchParams.delete('theme');
    window.history.replaceState(window.history.state, '', url);
  }

  applyPalette(palette);
}
