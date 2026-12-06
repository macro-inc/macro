import { parseCatalog } from '@core/fonts/catalog';
import type { GoogleFontSource } from '@core/fonts/google-source';
import type { FontResolution } from '@core/pptx-engine/types';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { PresentationFonts } from '../context/pptx-editor-context';
import { createPptxFontSource } from './create-pptx-font-source';

const catalog = async () =>
  parseCatalog([
    // Carlito is on Google too, but Calibri is already drawn with it.
    ['Carlito', 's', '47', '47', ''],
    ['Lobster', 'd', '4', '', ''],
    ['Gelasio', 'r', '47', '47', 'wght:400-700'],
    ['Roboto', 's', '123456789', '123456789', 'wght:100-900'],
    ['Noto Sans JP', 's', '123456789', '', 'wght:100-900'],
  ]);

/** An engine whose fonts are exactly the ones registered with it. */
function fakeEngine(deck: string[], text = 'Revenue') {
  const registered: string[] = [];
  const embedded: string[] = [];
  const fonts: PresentationFonts = {
    families: async () => deck,
    embeddedData: async (family) =>
      embedded.includes(family)
        ? new TextEncoder().encode(`${family} bytes`)
        : undefined,
    characters: async () => text,
    resolve: async (families) =>
      families.map((family): FontResolution => {
        if (embedded.includes(family)) return { family, kind: 'embedded' };
        if (registered.includes(family)) return { family, kind: 'exact' };
        if (family === 'Calibri')
          return { family, kind: 'substitute', drawnWith: 'Carlito' };
        if (family === 'Georgia')
          return registered.includes('Gelasio')
            ? { family, kind: 'substitute', drawnWith: 'Gelasio' }
            : { family, kind: 'substitute', drawnWith: 'Liberation Serif' };
        return { family, kind: 'fallback', drawnWith: 'Liberation Sans' };
      }),
    substitutes: async (family) =>
      family === 'Georgia'
        ? ['Gelasio', 'Liberation Serif']
        : family === 'Calibri'
          ? ['Carlito']
          : [],
    register: async (bytes) => {
      registered.push(new TextDecoder().decode(bytes));
      return 1;
    },
  };
  return { fonts, registered, embedded };
}

/** Google, answering each family's stylesheet with one Latin file. */
function fakeGoogle(): GoogleFontSource & {
  files: string[];
  stylesheets: string[];
} {
  const files: string[] = [];
  const stylesheets: string[] = [];
  return {
    files,
    stylesheets,
    stylesheet: async (url) => {
      stylesheets.push(url);
      const family = new URL(url).searchParams.get('family')?.split(':')[0];
      const name = (family ?? '').replace(/\+/g, ' ');
      return `@font-face { font-family: '${name}'; font-style: normal; font-weight: 100 900;
        src: url(https://g.test/${name}.woff2); unicode-range: U+0000-00FF; }`;
    },
    file: async (url) => {
      files.push(url);
      const name = decodeURIComponent(url.split('/').pop() ?? '').replace(
        '.woff2',
        ''
      );
      return new TextEncoder().encode(name).buffer as ArrayBuffer;
    },
  };
}

function setup(deck: string[], text?: string) {
  const engine = fakeEngine(deck, text);
  const google = fakeGoogle();
  let redraws = 0;
  const faces: [string, string][] = [];
  const source = createRoot(() => {
    const [recent] = createSignal<string[]>([]);
    return createPptxFontSource({
      fonts: engine.fonts,
      google,
      recentFamilies: recent,
      onFontsAdded: async () => {
        redraws++;
      },
      catalog,
      loadFace: async (name, bytes) => {
        faces.push([name, new TextDecoder().decode(bytes)]);
        return true;
      },
    });
  });
  return { source, engine, google, faces, redraws: () => redraws };
}

describe('the presentation font source', () => {
  it("loads the deck's Google families and catalog substitutes, then redraws once", async () => {
    const { source, engine, redraws } = setup([
      'Calibri',
      'Lobster',
      'Georgia',
    ]);
    await source.loadDeckFonts();
    expect(engine.registered.sort()).toEqual(['Gelasio', 'Lobster']);
    expect(redraws()).toBe(1);
    expect(source.inDeck()()).toEqual([
      { family: 'Calibri', status: 'substituted', substitute: 'Carlito' },
      { family: 'Lobster', category: 'display', status: 'available' },
      { family: 'Georgia', status: 'substituted', substitute: 'Gelasio' },
    ]);
  });

  it('loads a picked family before it is applied', async () => {
    const { source, engine, google } = setup([]);
    await source.loadDeckFonts();
    await source.ensure('Roboto');
    expect(engine.registered).toEqual(['Roboto']);
    // Picking it again downloads nothing more.
    await source.ensure('Roboto');
    expect(google.files).toHaveLength(1);
  });

  it('lists the common fonts first, then the catalog, filtered by the query', async () => {
    const { source } = setup([]);
    await source.loadDeckFonts();
    const all = source.search('').map((e) => e.family);
    expect(all.slice(0, 2)).toEqual(['Arial', 'Arial Black']);
    expect(all.slice(-5)).toEqual([
      'Carlito',
      'Lobster',
      'Gelasio',
      'Roboto',
      'Noto Sans JP',
    ]);
    expect(source.search('lob').map((e) => e.family)).toEqual(['Lobster']);
  });

  it("loads a font for the deck's Japanese text, which no bundled face draws", async () => {
    const { source, engine } = setup(['Calibri'], '売上高は Revenue');
    await source.loadDeckFonts();
    expect(engine.registered).toContain('Noto Sans JP');
    // Its family isn't one the deck names.
    expect(
      source
        .inDeck()()
        .map((e) => e.family)
    ).toEqual(['Calibri']);
  });

  it("previews a row's name in the face the deck draws it with", async () => {
    const { source, google } = setup(['Calibri']);
    await source.loadDeckFonts();
    google.stylesheets.length = 0;
    // Calibri is drawn with Carlito: its name is fetched in Carlito.
    await source.preview?.('Calibri');
    expect(google.stylesheets).toHaveLength(1);
    const url = new URL(google.stylesheets[0]);
    expect(url.searchParams.get('family')?.split(':')[0]).toBe('Carlito');
    expect(url.searchParams.get('text')).toBe('Calibri');
    // A family with nothing to show it in fetches nothing.
    expect(await source.preview?.('Nowhere Sans')).toBeUndefined();
    expect(google.stylesheets).toHaveLength(1);
  });

  it("previews a font the deck embeds in its own bytes, not Google's", async () => {
    const { source, engine, google, faces } = setup(['Lobster']);
    engine.embedded.push('Lobster');
    await source.loadDeckFonts();
    google.stylesheets.length = 0;
    const name = await source.preview?.('Lobster');
    expect(name).toMatch(/^pptx-embedded \d+ Lobster$/);
    expect(faces).toEqual([[name, 'Lobster bytes']]);
    expect(google.stylesheets).toEqual([]);
    // Loaded once.
    await source.preview?.('Lobster');
    expect(faces).toHaveLength(1);
    // Another open deck's Lobster may be another face: it gets its own name.
    const other = setup(['Lobster']);
    other.engine.embedded.push('Lobster');
    await other.source.loadDeckFonts();
    expect(await other.source.preview?.('Lobster')).not.toBe(name);
  });

  it('previews an embedded font asked for while the deck fonts still resolve', async () => {
    const { source, engine, google } = setup(['Lobster']);
    engine.embedded.push('Lobster');
    const loading = source.loadDeckFonts();
    const preview = source.preview?.('Lobster');
    await loading;
    expect(await preview).toMatch(/^pptx-embedded \d+ Lobster$/);
    expect(google.stylesheets).toEqual([]);
  });
});
