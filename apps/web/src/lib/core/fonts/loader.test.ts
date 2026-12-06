import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { parseCatalog } from './catalog';
import type { GoogleFontSource } from './google-source';
import { createGoogleFonts } from './loader';

const catalog = async () =>
  parseCatalog([
    ['Roboto', 's', '123456789', '123456789', 'wght:100-900'],
    ['Lato', 's', '13479', '13479', ''],
  ]);

const CSS = `
@font-face { font-family: 'Roboto'; font-style: normal; font-weight: 100 900;
  src: url(https://g.test/cyr.woff2); unicode-range: U+0400-045F; }
@font-face { font-family: 'Roboto'; font-style: normal; font-weight: 100 900;
  src: url(https://g.test/latin.woff2); unicode-range: U+0000-00FF; }`;

function setup() {
  const requests: string[] = [];
  const registered: string[] = [];
  const source: GoogleFontSource = {
    stylesheet: async (url) => {
      requests.push(url);
      return CSS;
    },
    file: async (url) => {
      requests.push(url);
      return new ArrayBuffer(8);
    },
  };
  const fonts = createRoot(() =>
    createGoogleFonts({
      source,
      register: async (_bytes, family) => {
        registered.push(family);
        return true;
      },
      catalog,
      previewPrefix: 'test-preview',
    })
  );
  return { fonts, requests, registered };
}

const REGULAR = { weight: 400, italic: false };

describe('Google Fonts on demand', () => {
  it('fetches the files a text needs once, and registers them under the asked name', async () => {
    const { fonts, requests, registered } = setup();
    expect(await fonts.ensure('roboto', REGULAR, 'Hello')).toBe(true);
    expect(await fonts.ensure('Roboto', REGULAR, 'Привет')).toBe(true);
    expect(requests.filter((r) => r.startsWith('https://g.test/'))).toEqual([
      'https://g.test/latin.woff2',
      'https://g.test/cyr.woff2',
    ]);
    expect(
      requests.filter((r) => r.includes('fonts.googleapis.com'))
    ).toHaveLength(1);
    expect(registered).toEqual(['roboto', 'Roboto']);
    expect(fonts.fileCount()).toBe(2);
  });

  it('loads nothing for a family Google does not have', async () => {
    const { fonts, requests } = setup();
    expect(await fonts.ensure('Calibri', REGULAR)).toBe(false);
    expect(requests).toEqual([]);
  });

  it('lists the weights a family serves', async () => {
    const { fonts } = setup();
    await fonts.loadCatalog();
    expect(fonts.has('LATO')).toBe(true);
    expect(fonts.weightsOf('Lato')).toEqual([100, 300, 400, 700, 900]);
    expect(fonts.weightsOf('Roboto')).toHaveLength(9);
    expect(fonts.weightsOf('Calibri')).toBeUndefined();
  });
});
