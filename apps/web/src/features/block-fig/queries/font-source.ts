/**
 * Fonts for laying out a design's text, from Google Fonts
 * (`@core/fonts/google-source`) and from this computer: the Local Font
 * Access API (Chromium; asks permission once).
 */

import { createGoogleFontSource } from '@core/fonts/google-source';
import type {
  FigFontSource,
  LocalFontFile,
} from '../context/fig-viewer-context';

interface FontData {
  family: string;
  style: string;
  fullName: string;
  postscriptName: string;
  blob: () => Promise<Blob>;
}

type LocalFontWindow = Window & {
  queryLocalFonts?: () => Promise<FontData[]>;
};

const toFile = (f: FontData): LocalFontFile => ({
  family: f.family,
  style: f.style,
  fullName: f.fullName,
  postscriptName: f.postscriptName,
  bytes: async () => (await f.blob()).arrayBuffer(),
});

async function queryLocal(): Promise<LocalFontFile[]> {
  const query = (window as LocalFontWindow).queryLocalFonts;
  if (!query) return [];
  return (await query.call(window)).map(toFile);
}

/** Google Fonts and this computer's fonts, as the app loads them. */
export function createFontSource(): FigFontSource {
  const local = typeof window !== 'undefined' && 'queryLocalFonts' in window;
  return {
    ...createGoogleFontSource(),
    localFonts: local ? queryLocal : undefined,
    grantedLocalFonts: local
      ? async () => {
          try {
            const status = await navigator.permissions.query({
              name: 'local-fonts' as PermissionName,
            });
            return status.state === 'granted' ? await queryLocal() : null;
          } catch {
            return null;
          }
        }
      : undefined,
  };
}
