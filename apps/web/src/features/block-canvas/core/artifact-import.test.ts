import { ARTIFACT_HTML_MAX_LENGTH } from '@macro-inc/graphics';
import { describe, expect, it } from 'vitest';
import {
  type ArtifactImport,
  placeComponentNames,
  placeDeckStyle,
  readArtifactImport,
  withImportedImages,
  withinCanvasLimits,
} from './artifact-import';

const IMAGE = 'a'.repeat(32);

const slide = (id: string, body: string) =>
  `<section id="${id}" class="slide">${body}</section>`;

function deckFiles(deck: Record<string, unknown>, root = 'project/') {
  return {
    [`${root}deck.json`]: JSON.stringify(deck),
    [`${root}deck.css`]: '.slide { color: #123456; }',
    [`${root}slides/intro.html`]: slide('intro', '<h1>Intro</h1>'),
    [`${root}slides/plan.html`]: slide(
      'plan',
      `<img src="/_blob/${IMAGE}"><h2>Plan</h2>`
    ),
  };
}

const read = (files: Record<string, string>): ArtifactImport =>
  readArtifactImport(files)._unsafeUnwrap();

describe('readArtifactImport: decks', () => {
  it('lays the slides out in a row in the deck order', () => {
    const deck = read(
      deckFiles({ order: ['plan', 'intro'], format: { shared: [] } })
    );

    expect(deck.kind).toBe('deck');
    expect(deck.artifacts.map(({ title, x, y }) => [title, x, y])).toEqual([
      ['plan', 0, 0],
      ['intro', 2080, 0],
    ]);
    expect(deck.artifacts[0]).toMatchObject({
      width: 1920,
      height: 1080,
      designWidth: 1920,
      designHeight: 1080,
    });
  });

  it('reads 4:3 decks at their own size', () => {
    const deck = read(deckFiles({ order: ['intro'], size: '4:3' }));
    expect(deck.artifacts[0]).toMatchObject({ width: 1440, height: 1080 });
  });

  it('skips slides the order names but the project lacks', () => {
    const deck = read(deckFiles({ order: ['intro', 'missing', 7] }));
    expect(deck.artifacts.map(({ title }) => title)).toEqual(['intro']);
  });

  it('keeps the shared style with its fonts imported first, from faces keyed by name', () => {
    const deck = read(
      deckFiles({
        order: ['intro'],
        format: { shared: ['project/deck.css'] },
        faces: {
          Display: {
            family: 'Display',
            href: 'https://fonts.googleapis.com/css2?family=Roboto+Slab:wght@400',
          },
          Unsafe: { family: 'Unsafe', href: 'https://example.com/font.css' },
        },
      })
    );

    expect(deck.deckStyle).toBe(
      '@import url("https://fonts.googleapis.com/css2?family=Roboto+Slab:wght@400");\n.slide { color: #123456; }'
    );
  });

  it('also reads faces written as a list', () => {
    const deck = read(
      deckFiles({
        order: ['intro'],
        faces: [{ href: 'https://fonts.googleapis.com/css2?family=Inter' }],
      })
    );
    expect(deck.deckStyle).toBe(
      '@import url("https://fonts.googleapis.com/css2?family=Inter");\n'
    );
  });

  it('collects the uploaded images the slides name', () => {
    const deck = read(deckFiles({ order: ['intro', 'plan'] }));
    expect(deck.imageIds).toEqual([IMAGE]);
  });

  it('finds the project inside a folder picked above it', () => {
    const deck = read(deckFiles({ order: ['intro'] }, 'Downloads/My deck/'));
    expect(deck.artifacts).toHaveLength(1);
  });

  it('refuses a deck whose index cannot be read', () => {
    const result = readArtifactImport({ 'project/deck.json': '{ not json' });
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'invalid-index',
      path: 'project/deck.json',
    });
  });

  it('refuses a deck with no slides', () => {
    const result = readArtifactImport({
      'deck.json': JSON.stringify({ order: ['gone'] }),
    });
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'empty' });
  });
});

const component = (title: string) =>
  `<!doctype html><html><head><title>${title}</title></head><body><x-dc><div>${title}</div></x-dc></body></html>`;

describe('readArtifactImport: design canvases', () => {
  const canvas = {
    title: 'Board',
    order: ['project/b.dc.html', 'project/missing.dc.html'],
    boards: {
      'project/a.dc.html': { x: 10, y: 20, w: 400, h: 300, title: 'First' },
      'project/b.dc.html': { x: 500, y: 20, w: 400, h: 300 },
      'project/c.dc.html': { x: 0, y: 0, w: 0, h: 300 },
    },
    notes: {
      one: { text: 'Section', x: 10, y: -40 },
      blank: { x: 0, y: 0 },
    },
  };
  const files = {
    'project/canvas.json': JSON.stringify(canvas),
    'project/a.dc.html': component('A'),
    'project/b.dc.html': component('B'),
    'project/c.dc.html': component('C'),
  };

  it('places listed boards first, then the rest, at their sizes', () => {
    const design = read(files);

    expect(design.kind).toBe('design');
    expect(design.title).toBe('Board');
    expect(
      design.artifacts.map(({ title, x, y, width, height }) => [
        title,
        x,
        y,
        width,
        height,
      ])
    ).toEqual([
      ['b', 500, 20, 400, 300],
      ['First', 10, 20, 400, 300],
    ]);
  });

  it('names each component by its path so others can import it', () => {
    const design = read(files);
    const parsed = new DOMParser().parseFromString(
      design.artifacts[0]!.html,
      'text/html'
    );
    expect(
      parsed.querySelector('meta[name="dc-file"]')?.getAttribute('content')
    ).toBe('b');
  });

  it('turns notes with text into headings', () => {
    expect(read(files).headings).toEqual([{ text: 'Section', x: 10, y: -40 }]);
  });

  it('refuses a canvas without boards', () => {
    const result = readArtifactImport({ 'canvas.json': '{}' });
    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'invalid-index',
      path: 'canvas.json',
    });
  });
});

describe('readArtifactImport', () => {
  it('asks for the project when no index was picked', () => {
    const result = readArtifactImport({ 'slides/a.html': slide('a', '') });
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'no-index' });
  });
});

describe('withImportedImages', () => {
  it('points each uploaded image at its new reference and leaves the rest', () => {
    const other = 'b'.repeat(32);
    const imported: ArtifactImport = {
      kind: 'deck',
      title: undefined,
      artifacts: [
        {
          title: 'a',
          html: `<img src="/_blob/${IMAGE}"><img src="/_blob/${other}">`,
          x: 0,
          y: 0,
          width: 1,
          height: 1,
          designWidth: 1,
          designHeight: 1,
        },
      ],
      headings: [],
      deckStyle: `.a { background: url(/_blob/${IMAGE}); }`,
      imageIds: [IMAGE, other],
    };

    const rewritten = withImportedImages(imported, (id) =>
      id === IMAGE ? 'macro-static:one' : undefined
    );

    expect(rewritten.artifacts[0]!.html).toBe(
      `<img src="macro-static:one"><img src="/_blob/${other}">`
    );
    expect(rewritten.deckStyle).toBe(
      '.a { background: url(macro-static:one); }'
    );
  });
});

describe('placeDeckStyle', () => {
  const deck = () =>
    read(
      deckFiles({ order: ['intro', 'plan'], format: { shared: ['deck.css'] } })
    );

  it('uses the canvas deck style when the canvas has none or the same', () => {
    const placed = placeDeckStyle(deck(), {});
    expect(placed.style?.name).toBe('deck');
    expect(placed.value.artifacts[0]!.html).not.toContain('data-deck-style');

    const same = placeDeckStyle(deck(), { deck: deck().deckStyle! });
    expect(same.style?.name).toBe('deck');
  });

  it('names a different style apart, on every slide', () => {
    const placed = placeDeckStyle(deck(), { deck: 'h1 { color: red }' });
    expect(placed.style?.name).toBe('deck-2');
    for (const artifact of placed.value.artifacts)
      expect(artifact.html).toContain('data-deck-style="deck-2"');
  });

  it('keeps clear of slides added by hand, which name the deck style', () => {
    const placed = placeDeckStyle(deck(), {}, ['deck']);
    expect(placed.style?.name).toBe('deck-2');
  });
});

describe('placeComponentNames', () => {
  const importing = (template: string) =>
    `<!doctype html><html><head></head><body><x-dc>${template}</x-dc></body></html>`;
  const design = () =>
    read({
      'project/canvas.json': JSON.stringify({
        boards: {
          'project/card.dc.html': { x: 0, y: 0, w: 400, h: 300 },
          'project/page.dc.html': { x: 500, y: 0, w: 400, h: 300 },
        },
      }),
      'project/card.dc.html': importing('<div>Card</div>'),
      'project/page.dc.html': importing('<dc-import name="card"></dc-import>'),
    });
  const parse = (html: string) =>
    new DOMParser().parseFromString(html, 'text/html');

  it('renames a component the canvas already has, and its imports', () => {
    const placed = placeComponentNames(design(), ['card', 'card-2']);
    const [card, page] = placed.artifacts.map((artifact) =>
      parse(artifact.html)
    );
    expect(
      card!.querySelector('meta[name="dc-file"]')?.getAttribute('content')
    ).toBe('card-3');
    expect(
      page!.querySelector('meta[name="dc-file"]')?.getAttribute('content')
    ).toBe('page');
    expect(page!.querySelector('dc-import')?.getAttribute('name')).toBe(
      'card-3'
    );
  });

  it('leaves a design whose names are free as it is', () => {
    const value = design();
    expect(placeComponentNames(value, ['other'])).toBe(value);
  });
});

describe('withinCanvasLimits', () => {
  const deck = () =>
    read(deckFiles({ order: ['intro', 'plan'], format: { shared: [] } }));

  it('leaves out, by name, what is too long to write', () => {
    const value = deck();
    const tooLong = {
      ...value,
      artifacts: [
        value.artifacts[0]!,
        {
          ...value.artifacts[1]!,
          html: `<section>${'x'.repeat(ARTIFACT_HTML_MAX_LENGTH)}</section>`,
        },
      ],
    };
    const limited = withinCanvasLimits(tooLong)._unsafeUnwrap();
    expect(limited.value.artifacts.map((artifact) => artifact.title)).toEqual([
      'intro',
    ]);
    expect(limited.leftOut).toEqual(['plan']);
  });

  it('stores only the images of what it keeps', () => {
    const kept = 'a'.repeat(32);
    const dropped = 'b'.repeat(32);
    const value = deck();
    const limited = withinCanvasLimits({
      ...value,
      artifacts: [
        {
          ...value.artifacts[0]!,
          html: `<section><img src="/_blob/${kept}"></section>`,
        },
        {
          ...value.artifacts[1]!,
          html: `<section><img src="/_blob/${dropped}">${'x'.repeat(ARTIFACT_HTML_MAX_LENGTH)}</section>`,
        },
      ],
      imageIds: [kept, dropped],
    })._unsafeUnwrap();
    expect(limited.value.imageIds).toEqual([kept]);
  });

  it('refuses a deck whose style is too long for the library', () => {
    const value = { ...deck(), deckStyle: 'x'.repeat(70_000) };
    expect(withinCanvasLimits(value)._unsafeUnwrapErr().kind).toBe('too-large');
  });
});
