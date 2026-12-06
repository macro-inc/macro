import { afterEach, expect, test } from 'bun:test';
import { Macro, Presentation, PresentationChangedError } from '../src/macro';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

const macro = () =>
  new Macro({
    token: 'test-user-token',
    hosts: { storage: 'https://storage.example.test' },
  });

/** Record each request and answer it with `body`. */
function respondWith(body: unknown): Request[] {
  const requests: Request[] = [];
  globalThis.fetch = (async (input, init) => {
    requests.push(input instanceof Request ? input : new Request(input, init));
    return Response.json(body);
  }) as typeof fetch;
  return requests;
}

function target(request: Request): string {
  const url = new URL(request.url);
  return `${request.method} ${url.pathname}${url.search}`;
}

test('a presentation reads the requested slides as structured data', async () => {
  const structure = {
    version: 4,
    slideCount: 3,
    width: 960,
    height: 540,
    layouts: [],
    theme: { colors: [] },
    slides: [],
  };
  const requests = respondWith(structure);
  const client = macro();

  const read = await client.documents
    .presentation(client.documents.byId('deck-1'))
    .read({ slides: [2, 3] });

  expect(read).toEqual(structure);
  expect(requests.map(target)).toEqual([
    'GET /documents/deck-1/presentation/structure?slide=2&slide=3',
  ]);
});

test('a presentation describes the requested slides as text', async () => {
  const requests = respondWith({ content: 'Presentation: 3 slides' });
  const client = macro();

  const content = await client.documents
    .presentation(client.documents.byId('deck-1'))
    .describe({ slides: [2] });

  expect(content).toBe('Presentation: 3 slides');
  expect(requests.map(target)).toEqual([
    'GET /documents/deck-1/presentation?slide=2',
  ]);
});

test('applyEdits sends the operations and expected version, and returns the new version', async () => {
  const requests = respondWith({
    documentId: 'deck-1',
    created: [{ slide: 257 }],
    structureChanged: true,
    changedSlides: 'Slide 2 (id 257): Appendix',
    version: 5,
  });
  const client = macro();

  const edited = await client.documents
    .presentation(client.documents.byId('deck-1'))
    .applyEdits(
      [
        { op: 'setText', slide: 256, shape: 2, text: 'Quarterly results' },
        { op: 'addSlide', after: 256, title: 'Appendix' },
      ],
      { expectedVersion: 4 },
    );

  expect(edited).toEqual({
    version: 5,
    created: [{ slide: 257 }],
    structureChanged: true,
    webUrl: 'https://macro.com/app/pptx/deck-1',
  });
  expect(requests.map(target)).toEqual([
    'POST /documents/deck-1/presentation/edits',
  ]);
  expect(await requests[0].json()).toEqual({
    operations: [
      { op: 'setText', slide: 256, shape: 2, text: 'Quarterly results' },
      { op: 'addSlide', after: 256, title: 'Appendix' },
    ],
    expectedVersion: 4,
  });
});

test('applyEdits on a deck that changed since the expected version throws PresentationChangedError', async () => {
  globalThis.fetch = (async () =>
    Response.json(
      { message: 'the presentation changed since version 4 (now 5)' },
      { status: 409 },
    )) as unknown as typeof fetch;
  const client = macro();

  const edit = client.documents
    .presentation(client.documents.byId('deck-1'))
    .applyEdits([{ op: 'setText', slide: 256, shape: 2, text: 'Stale' }], {
      expectedVersion: 4,
    });

  await expect(edit).rejects.toBeInstanceOf(PresentationChangedError);
});

test('copyEdited creates the edited copy and returns its presentation', async () => {
  const requests = respondWith({
    documentId: 'deck-2',
    created: [],
    structureChanged: false,
    changedSlides: 'Slide 1 (id 256): Résultats',
  });
  const client = macro();
  const project = client.projects.byId('project-1');

  const copy = await client.documents
    .presentation(client.documents.byId('deck-1'))
    .copyEdited('Results (French)', {
      project,
      operations: [{ op: 'setText', slide: 256, shape: 2, text: 'Résultats' }],
    });

  expect(copy.presentation).toBeInstanceOf(Presentation);
  expect(copy.presentation.id).toBe('deck-2');
  expect(requests.map(target)).toEqual([
    'POST /documents/deck-1/presentation/copy',
  ]);
  expect(await requests[0].json()).toEqual({
    name: 'Results (French)',
    projectId: 'project-1',
    operations: [{ op: 'setText', slide: 256, shape: 2, text: 'Résultats' }],
  });
});

test('readWord pages the live document', async () => {
  const requests = respondWith({ content: 'Word document with 12 blocks.' });

  const content = await macro()
    .documents.byId('contract-1')
    .readWord({ start: 3, count: 10 });

  expect(content).toBe('Word document with 12 blocks.');
  expect(requests.map(target)).toEqual([
    'GET /documents/contract-1/word?start=3&count=10',
  ]);
});

test('editWord sends the operations and tracked-change options', async () => {
  const requests = respondWith({ content: 'p3: Payment is due in 30 days.' });

  const changed = await macro()
    .documents.byId('contract-1')
    .editWord(
      [
        {
          type: 'replaceText',
          paragraph: 'p3',
          find: '60 days',
          replace: '30 days',
        },
      ],
      { trackChanges: true },
    );

  expect(changed).toBe('p3: Payment is due in 30 days.');
  expect(requests.map(target)).toEqual([
    'POST /documents/contract-1/word/edits',
  ]);
  expect(await requests[0].json()).toEqual({
    operations: [
      {
        type: 'replaceText',
        paragraph: 'p3',
        find: '60 days',
        replace: '30 days',
      },
    ],
    trackChanges: true,
  });
});

test('design files are read as text', async () => {
  const requests = respondWith({ content: 'Design: 2 pages' });
  const document = macro().documents.byId('file-1');

  await document.readDesign({ pages: [2] });
  await document.readPhotoshop();
  await document.readIllustrator();

  expect(requests.map(target)).toEqual([
    'GET /documents/file-1/design?page=2',
    'GET /documents/file-1/photoshop',
    'GET /documents/file-1/illustrator',
  ]);
});
