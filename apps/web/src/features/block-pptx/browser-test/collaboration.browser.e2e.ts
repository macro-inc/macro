import {
  type Browser,
  type BrowserContext,
  expect,
  type Page,
  test,
} from '@playwright/test';
import {
  collaboratorUrl,
  startFileStore,
  startSyncServer,
} from './sync-server';

const DECK = 'generated/kitchen-sink-financial.pptx';
// Slide 1 of the kitchen-sink deck (ids and positions in points).
const TITLE = { shape: 2, x: 72, y: 168, w: 816, h: 116 };
const SUBTITLE = { shape: 3, x: 144, y: 306, w: 672, h: 138 };

let sync: Awaited<ReturnType<typeof startSyncServer>>;
let files: Awaited<ReturnType<typeof startFileStore>>;

test.beforeAll(async () => {
  sync = await startSyncServer();
  files = await startFileStore(DECK);
});

test.afterAll(async () => {
  await sync?.server.dispose();
  await files?.close();
});

// Each person's context, closed after the test: the shared browser would
// otherwise keep every earlier test's editors, engine workers and sockets
// running.
const contexts: BrowserContext[] = [];

async function newPerson(browser: Browser) {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
  });
  contexts.push(context);
  return context.newPage();
}

test.afterEach(async () => {
  await Promise.all(contexts.splice(0).map((context) => context.close()));
});

let documentCount = 0;
const newDocument = () => `deck-${Date.now().toString(36)}-${documentCount++}`;

/**
 * Goes to `user`'s fixture page on `documentId` (each user on their own
 * origin), with `query` added; `stored` versions the file and autosaves to it.
 */
async function visit(
  page: Page,
  documentId: string,
  user: string,
  { stored = false, query = '' }: { stored?: boolean; query?: string } = {}
) {
  // The fixture's own port, under a name of the person's.
  const { port } = new URL(test.info().project.use.baseURL ?? '');
  const origin = `http://${user}.localhost:${port}`;
  const url = collaboratorUrl(
    origin,
    sync.url,
    documentId,
    `macro|${user}@example.com`,
    DECK,
    stored ? files.url : undefined
  );
  await page.goto(`${url}${stored ? '&autosave=200' : ''}${query}`);
}

/** Opens `user`'s editor on `documentId` and waits until it is live. */
async function join(
  page: Page,
  documentId: string,
  user: string,
  stored = false,
  query = ''
) {
  await visit(page, documentId, user, { stored, query });
  await expect(page.getByTestId('pptx-editor')).toBeVisible({
    timeout: 60_000,
  });
  await expect(page.getByTestId('fixture-collab')).toHaveText('connected');
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(8);
}

async function people(browser: Browser, names: string[]) {
  const documentId = newDocument();
  const pages: Page[] = [];
  for (const name of names) {
    const page = await newPerson(browser);
    await join(page, documentId, name);
    pages.push(page);
  }
  return { documentId, pages };
}

function shapeText(page: Page, slideIndex: number, shape: number) {
  return page.evaluate(
    async ({ slideIndex, shape }) => {
      const engine = window.pptxFixture.engine();
      if (!engine) return undefined;
      const deck = await engine.outline();
      const found = deck.slides[slideIndex]?.shapes.find((s) => s.id === shape);
      return found?.paragraphs?.map((p) => p.text).join('\n');
    },
    { slideIndex, shape }
  );
}

function slideNotes(page: Page, slideIndex: number) {
  return page.evaluate(async (slideIndex) => {
    const engine = window.pptxFixture.engine();
    if (!engine) return undefined;
    const deck = await engine.outline();
    return deck.slides[slideIndex]?.notes ?? '';
  }, slideIndex);
}

function sharedEntries(page: Page) {
  return page.evaluate(() => window.pptxFixture.collab?.entries());
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / 960;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

async function selectShape(page: Page, shape: typeof TITLE) {
  const at = await screen(page, shape.x + shape.w / 2, shape.y + shape.h / 2);
  await page.mouse.click(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

async function typeInto(page: Page, shape: typeof TITLE, text: string) {
  const at = await screen(page, shape.x + shape.w / 2, shape.y + shape.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  // A double-click starts editing with the word under it selected.
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
  await page.keyboard.type(text);
  await page.keyboard.press('Escape');
}

test('people see each other’s edits and selections live', async ({
  browser,
}) => {
  const {
    pages: [alice, bob],
  } = await people(browser, ['alice', 'bob']);

  await typeInto(alice, TITLE, ' (shared)');
  await expect
    .poll(() => shapeText(bob, 0, TITLE.shape))
    .toBe('Q3 FY2024 Earnings Review (shared)');
  await expect(bob.getByTestId('pptx-thumbnail').first()).toHaveAttribute(
    'aria-label',
    'Slide 1: Q3 FY2024 Earnings Review (shared)'
  );

  // Alice's selection shows on Bob's slide with her name.
  const at = await screen(
    alice,
    SUBTITLE.x + SUBTITLE.w / 2,
    SUBTITLE.y + SUBTITLE.h / 2
  );
  await alice.mouse.click(at.x, at.y);
  await expect(bob.getByTestId('pptx-peer-selection')).toHaveAttribute(
    'data-peer',
    'Alice'
  );
  await expect(bob.getByTestId('pptx-collaborator')).toHaveText('A');
  await expect(alice.getByTestId('pptx-collaborator')).toHaveText('B');
});

test('concurrent edits to one slide merge', async ({ browser }) => {
  const {
    pages: [alice, bob],
  } = await people(browser, ['alice', 'bob']);
  await Promise.all([
    typeInto(alice, TITLE, ' by Alice'),
    typeInto(bob, SUBTITLE, ' by Bob'),
  ]);
  for (const page of [alice, bob]) {
    await expect
      .poll(() => shapeText(page, 0, TITLE.shape))
      .toBe('Q3 FY2024 Earnings Review by Alice');
    await expect
      .poll(async () =>
        (await shapeText(page, 0, SUBTITLE.shape))?.endsWith(' by Bob')
      )
      .toBe(true);
  }
  await expect
    .poll(
      async () =>
        JSON.stringify(await sharedEntries(alice)) ===
        JSON.stringify(await sharedEntries(bob))
    )
    .toBe(true);
});

test('slides added at the same time both survive', async ({ browser }) => {
  const {
    pages: [alice, bob],
  } = await people(browser, ['alice', 'bob']);
  await Promise.all([
    alice.getByTestId('pptx-new-slide').click(),
    bob.getByTestId('pptx-new-slide').click(),
  ]);
  await expect(alice.getByTestId('pptx-thumbnail')).toHaveCount(10);
  await expect(bob.getByTestId('pptx-thumbnail')).toHaveCount(10);
});

test('undo takes back only your own change', async ({ browser }) => {
  const {
    pages: [alice, bob],
  } = await people(browser, ['alice', 'bob']);
  await typeInto(alice, TITLE, '!');
  await typeInto(bob, SUBTITLE, ' (Bob)');
  await expect
    .poll(async () =>
      (await shapeText(alice, 0, SUBTITLE.shape))?.endsWith(' (Bob)')
    )
    .toBe(true);
  await alice.getByTestId('pptx-stage').click({ position: { x: 5, y: 5 } });
  await alice.keyboard.press('ControlOrMeta+z');
  for (const page of [alice, bob]) {
    await expect
      .poll(() => shapeText(page, 0, TITLE.shape))
      .toBe('Q3 FY2024 Earnings Review');
    await expect
      .poll(async () =>
        (await shapeText(page, 0, SUBTITLE.shape))?.endsWith(' (Bob)')
      )
      .toBe(true);
  }
});

test('speaker notes reach others while they are still being typed', async ({
  browser,
}) => {
  const {
    pages: [alice, bob],
  } = await people(browser, ['alice', 'bob']);
  const before = (await slideNotes(alice, 0)) ?? '';
  const notes = alice.getByTestId('pptx-notes');
  await notes.click();
  await notes.press('ControlOrMeta+End');
  let finished = false;
  const typing = (async () => {
    // Never a pause long enough for a quiet-period commit.
    await notes.pressSequentially(' talking points for the review', {
      delay: 100,
    });
    finished = true;
  })();
  await expect
    .poll(async () => (await slideNotes(bob, 0))?.includes(' talk'))
    .toBe(true);
  expect(finished).toBe(false);
  await typing;
  const after = `${before} talking points for the review`;
  await expect.poll(() => slideNotes(bob, 0)).toBe(after);

  // The whole burst is one undo step.
  await alice.getByTestId('pptx-stage').click({ position: { x: 5, y: 5 } });
  await alice.keyboard.press('ControlOrMeta+z');
  for (const page of [alice, bob])
    await expect.poll(() => slideNotes(page, 0)).toBe(before);
});

test('someone joining later opens the shared edits', async ({ browser }) => {
  const {
    documentId,
    pages: [alice],
  } = await people(browser, ['alice']);
  await typeInto(alice, TITLE, ' v2');
  await expect
    .poll(() => shapeText(alice, 0, TITLE.shape))
    .toBe('Q3 FY2024 Earnings Review v2');
  const carol = await newPerson(browser);
  await join(carol, documentId, 'carol');
  await expect
    .poll(() => shapeText(carol, 0, TITLE.shape))
    .toBe('Q3 FY2024 Earnings Review v2');
});

/** Text of a shape on the first slide of the latest stored version. */
async function storedText(page: Page, shape: number) {
  return page.evaluate(async (shape) => {
    const deck = await window.pptxFixture.collab?.storedOutline();
    return deck?.slides[0]?.shapes
      .find((s) => s.id === shape)
      ?.paragraphs?.map((p) => p.text)
      .join('\n');
  }, shape);
}

/** Sets the title as an agent's edit does: a stored version nobody is told about. */
function agentEdit(page: Page, text: string) {
  return page.evaluate(
    ({ shape, text }) =>
      window.pptxFixture.externalEdit([
        { op: 'setText', slide: 256, shape, text },
      ]),
    { shape: TITLE.shape, text }
  );
}

test('an agent’s edit stored while nobody has the deck open is kept', async ({
  browser,
}) => {
  const documentId = newDocument();
  const alice = await newPerson(browser);
  await join(alice, documentId, 'alice', true);
  await typeInto(alice, SUBTITLE, ' (Alice)');
  await expect
    .poll(() => alice.evaluate(() => window.pptxFixture.saves()))
    .toBe(1);
  // The agent edits the stored file; then everyone leaves.
  await agentEdit(alice, 'Agent title');
  await alice.context().close();

  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', true);
  await expect.poll(() => shapeText(bob, 0, TITLE.shape)).toBe('Agent title');
  expect(await shapeText(bob, 0, SUBTITLE.shape)).toMatch(/ \(Alice\)$/);

  // Bob's save keeps the agent's edit.
  await typeInto(bob, SUBTITLE, ' (Bob)');
  await expect
    .poll(() => storedText(bob, SUBTITLE.shape))
    .toMatch(/ \(Alice\) \(Bob\)$/);
  expect(await storedText(bob, TITLE.shape)).toBe('Agent title');
});

test('an open editor never saves over an agent’s edit it was not told about', async ({
  browser,
}) => {
  const documentId = newDocument();
  const alice = await newPerson(browser);
  await join(alice, documentId, 'alice', true);
  await typeInto(alice, SUBTITLE, ' (one)');
  await expect
    .poll(() => alice.evaluate(() => window.pptxFixture.saves()))
    .toBe(1);

  await agentEdit(alice, 'Agent title');
  // Alice's next save is refused, brings the agent's version in, and saves
  // on top of it.
  await typeInto(alice, SUBTITLE, ' (two)');
  await expect
    .poll(() => storedText(alice, SUBTITLE.shape))
    .toMatch(/ \(one\) \(two\)$/);
  expect(await storedText(alice, TITLE.shape)).toBe('Agent title');
  await expect.poll(() => shapeText(alice, 0, TITLE.shape)).toBe('Agent title');
  expect(await alice.evaluate(() => window.pptxFixture.errors())).toEqual([]);
});

test('an agent’s edit landing between two people’s edits keeps all three', async ({
  browser,
}) => {
  const documentId = newDocument();
  const alice = await newPerson(browser);
  const bob = await newPerson(browser);
  await join(alice, documentId, 'alice', true);
  await join(bob, documentId, 'bob', true);
  await typeInto(alice, SUBTITLE, ' (Alice)');
  await expect
    .poll(() => storedText(alice, SUBTITLE.shape))
    .toMatch(/ \(Alice\)$/);

  // The agent stores a version neither editor was told about; Bob then edits,
  // so the next save is refused and the deck catches up under both of them.
  await agentEdit(alice, 'Agent title');
  await typeInto(bob, SUBTITLE, ' (Bob)');
  await expect
    .poll(() => storedText(bob, SUBTITLE.shape))
    .toMatch(/ \(Alice\) \(Bob\)$/);
  expect(await storedText(bob, TITLE.shape)).toBe('Agent title');
  for (const page of [alice, bob]) {
    await expect
      .poll(() => shapeText(page, 0, TITLE.shape))
      .toBe('Agent title');
    await expect
      .poll(() => shapeText(page, 0, SUBTITLE.shape))
      .toMatch(/ \(Alice\) \(Bob\)$/);
    expect(await page.evaluate(() => window.pptxFixture.errors())).toEqual([]);
  }
});

/** The layout the shared maps are in, as a peer's document has them. */
async function sharedFormat(page: Page) {
  return (await sharedEntries(page))?.pptxMeta?.format;
}

/**
 * Whether slide 1's title and subtitle entries hold their text, as format 1
 * writes them (format 2 leaves a placeholder; table cells stay in the shape
 * in both).
 */
async function shapesHoldText(page: Page) {
  const shapes = (await sharedEntries(page))?.pptxShapes ?? {};
  return [TITLE, SUBTITLE].some((shape) => {
    const xml = shapes[`/ppt/slides/slide1.xml|${shape.shape}`];
    return typeof xml === 'string' && xml.includes('<a:t>');
  });
}

const STATE = (page: Page) =>
  page.evaluate(() => window.pptxFixture.collab?.state());

const NEWER_VERSION = /^error: This presentation was saved by a newer version/;

test('opening with the upgrade on moves a presentation to shared text, and others follow', async ({
  browser,
}) => {
  const documentId = newDocument();
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  expect(await shapesHoldText(bob)).toBe(false);
  const alice = await newPerson(browser);
  await join(alice, documentId, 'alice');
  await typeInto(bob, TITLE, ' (Bob)');
  await typeInto(alice, SUBTITLE, ' (Alice)');
  for (const page of [alice, bob]) {
    await expect
      .poll(() => shapeText(page, 0, TITLE.shape))
      .toMatch(/ \(Bob\)$/);
    await expect
      .poll(() => shapeText(page, 0, SUBTITLE.shape))
      .toMatch(/ \(Alice\)$/);
  }
  await expect
    .poll(async () => JSON.stringify(await sharedEntries(alice)))
    .toBe(JSON.stringify(await sharedEntries(bob)));
  expect(await shapesHoldText(alice)).toBe(false);
});

test('a presentation stays in format 1 while someone on a format-1-only version is in it', async ({
  browser,
}) => {
  const documentId = newDocument();
  const old = await newPerson(browser);
  await join(old, documentId, 'old', false, '&reads=1');
  // Present in the room, saying it reads format 1 (versions from before
  // that field say nothing, which counts the same).
  await selectShape(old, TITLE);
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await expect
    .poll(() => bob.evaluate(() => window.pptxFixture.collab?.peers().length))
    .toBe(1);
  // Bob's editor is open: it has decided, and left the room as it was.
  await expect(bob.getByTestId('pptx-editor')).toBeVisible();
  expect(await sharedFormat(bob)).toBe('1');
  await typeInto(old, TITLE, ' (old)');
  await expect.poll(() => shapeText(bob, 0, TITLE.shape)).toMatch(/ \(old\)$/);
  expect(await sharedFormat(old)).toBe('1');
});

test('a format-1-only version refuses a presentation moved to format 2 under it, and writes nothing more', async ({
  browser,
}) => {
  const documentId = newDocument();
  const old = await newPerson(browser);
  await join(old, documentId, 'old', false, '&reads=1');
  // Someone moves the room anyway (the guard above would have stopped them).
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=force');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  // The old version stops editing and says to reload.
  await expect.poll(() => STATE(old)).toMatch(NEWER_VERSION);
  await expect(old.getByTestId('pptx-editor')).toHaveCount(0);
  // Keys pressed there go nowhere; the room keeps only format-2 entries.
  await old.keyboard.type('stray');
  await typeInto(bob, TITLE, ' (Bob)');
  await expect.poll(() => shapeText(bob, 0, TITLE.shape)).toMatch(/ \(Bob\)$/);
  await bob.waitForTimeout(1_000);
  expect(await shapesHoldText(bob)).toBe(false);
  expect(await sharedFormat(bob)).toBe('2');
});

test('a format-1-only version refuses a presentation already in format 2', async ({
  browser,
}) => {
  const documentId = newDocument();
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  const old = await newPerson(browser);
  await visit(old, documentId, 'old', { query: '&reads=1' });
  await expect.poll(() => STATE(old)).toMatch(NEWER_VERSION);
  await expect(old.getByTestId('pptx-editor')).toHaveCount(0);
  expect(await shapesHoldText(bob)).toBe(false);
});
