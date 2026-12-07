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

function firstSlideShapeX(page: Page, id: number) {
  return page.evaluate(async (shapeId) => {
    const outline = await window.pptxFixture.engine()?.outline();
    return outline?.slides[0]?.shapes.find((shape) => shape.id === shapeId)?.x;
  }, id);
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

/** Starts editing `shape`'s text at its end, and leaves it editing. */
async function typeIntoOpen(page: Page, shape: typeof TITLE) {
  const at = await screen(page, shape.x + shape.w / 2, shape.y + shape.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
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
 * Whether any of these slide-1 shapes' entries holds its text, as format 1
 * writes them. Format 2 leaves a placeholder once the shape is edited (an
 * upgrade leaves untouched shapes as they were).
 */
async function shapesHoldText(page: Page, shapes = [TITLE, SUBTITLE]) {
  const entries = (await sharedEntries(page))?.pptxShapes ?? {};
  return shapes.some((shape) => {
    const xml = entries[`/ppt/slides/slide1.xml|${shape.shape}`];
    return typeof xml === 'string' && xml.includes('<a:t>');
  });
}

/** How many shared texts the room holds (format 2). */
async function sharedTextCount(page: Page) {
  return Object.keys((await sharedEntries(page))?.pptxText ?? {}).length;
}

const STATE = (page: Page) =>
  page.evaluate(() => window.pptxFixture.collab?.state());

const NEWER_VERSION = /^error: This presentation was saved by a newer version/;

/** Past the time an editor takes to decide whether it is alone (5 s). */
const DECIDED_MS = 8_000;

test('an editor alone with the upgrade on moves a presentation to shared text, and others follow', async ({
  browser,
}) => {
  const documentId = newDocument();
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  expect(await sharedTextCount(bob)).toBeGreaterThan(0);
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
  // Both edited shapes now leave their text to the shared texts.
  expect(await shapesHoldText(alice)).toBe(false);
});

test('undoing a move after an upgrade keeps another editor’s text', async ({
  browser,
}) => {
  const documentId = newDocument();
  const alice = await newPerson(browser);
  await join(alice, documentId, 'alice', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(alice)).toBe('2');
  expect(await shapesHoldText(alice)).toBe(true);

  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob');
  await alice.evaluate(async (title) => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('Missing presentation engine');
    const [slide] = (await engine.outline()).slides;
    if (!slide) throw new Error('Missing first slide');
    await engine.apply([
      {
        op: 'setTransform',
        slide: slide.id,
        shape: title.shape,
        x: title.x + 8,
      },
    ]);
  }, TITLE);
  await expect.poll(() => firstSlideShapeX(bob, TITLE.shape)).toBe(TITLE.x + 8);
  expect(await shapesHoldText(bob, [SUBTITLE])).toBe(true);
  await typeInto(bob, SUBTITLE, ' (Bob)');
  await expect
    .poll(() => shapeText(alice, 0, SUBTITLE.shape))
    .toMatch(/ \(Bob\)$/);

  await alice.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('Missing presentation engine');
    await engine.undo();
  });
  for (const page of [alice, bob]) {
    await expect.poll(() => firstSlideShapeX(page, TITLE.shape)).toBe(TITLE.x);
    await expect
      .poll(() => shapeText(page, 0, SUBTITLE.shape))
      .toMatch(/ \(Bob\)$/);
    expect(await shapesHoldText(page, [SUBTITLE])).toBe(false);
  }
});

test('a presentation stays in format 1 while someone else, on any version, is in it', async ({
  browser,
}) => {
  const documentId = newDocument();
  const old = await newPerson(browser);
  // Its editor shows presence, as every version's does.
  await join(old, documentId, 'old', false, '&reads=1');
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await bob.waitForTimeout(DECIDED_MS);
  expect(await sharedFormat(bob)).toBe('1');
  await typeInto(old, TITLE, ' (old)');
  await expect.poll(() => shapeText(bob, 0, TITLE.shape)).toMatch(/ \(old\)$/);
  expect(await sharedFormat(old)).toBe('1');
});

test('two editors opening a presentation at once, typing as they decide, lose nothing, and it moves later', async ({
  browser,
}) => {
  const documentId = newDocument();
  const alice = await newPerson(browser);
  const bob = await newPerson(browser);
  await Promise.all([
    join(alice, documentId, 'alice', false, '&upgrade=1'),
    join(bob, documentId, 'bob', false, '&upgrade=1'),
  ]);
  // Both type from the start, through the moment each decides (5 s after
  // its first sync): each sees the other, so neither moves the room. (In
  // different boxes: two people in one box is what format 1 loses keys in,
  // and why the room moves at all.)
  const keys = 24;
  const typing = async (page: Page, shape: typeof TITLE, key: string) => {
    await typeIntoOpen(page, shape);
    await page.keyboard.type(key.repeat(keys), { delay: 350 });
    await page.keyboard.press('Escape');
  };
  await Promise.all([typing(alice, TITLE, '#'), typing(bob, SUBTITLE, '~')]);
  const count = (text: string | undefined, ch: string) =>
    (text ?? '').split(ch).length - 1;
  const keysIn = async (page: Page) => [
    count(await shapeText(page, 0, TITLE.shape), '#'),
    count(await shapeText(page, 0, SUBTITLE.shape), '~'),
  ];
  for (const page of [alice, bob])
    await expect.poll(() => keysIn(page)).toEqual([keys, keys]);
  expect(await sharedFormat(alice)).toBe('1');
  // Once someone is alone in it, their open moves it, every key kept.
  await alice.close();
  await bob.close();
  const carol = await newPerson(browser);
  await join(carol, documentId, 'carol', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(carol), { timeout: 30_000 }).toBe('2');
  expect(await keysIn(carol)).toEqual([keys, keys]);
  // Now two people typing in one box keep every key.
  const dave = await newPerson(browser);
  await join(dave, documentId, 'dave');
  await Promise.all([typing(carol, TITLE, '+'), typing(dave, TITLE, '=')]);
  for (const page of [carol, dave])
    await expect
      .poll(async () => {
        const text = await shapeText(page, 0, TITLE.shape);
        return [count(text, '+'), count(text, '=')];
      })
      .toEqual([keys, keys]);
});

test('a format-1-only version refuses a presentation moved to format 2 under it, and writes nothing more', async ({
  browser,
}) => {
  const documentId = newDocument();
  const old = await newPerson(browser);
  await join(old, documentId, 'old', false, '&reads=1');
  // The room moves while it is open anyway (`force` skips the check that
  // the editor is alone: say its presence reached the other editor late).
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=force');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  // The old version stops editing and says to reload.
  await expect.poll(() => STATE(old)).toMatch(NEWER_VERSION);
  await expect(old.getByTestId('pptx-editor')).toHaveCount(0);
  // From then on it writes nothing to the room.
  const after = JSON.stringify(await sharedEntries(bob));
  await old.keyboard.type('stray');
  await old.waitForTimeout(2_000);
  expect(JSON.stringify(await sharedEntries(bob))).toBe(after);
});

test('a format-1-only version refuses a presentation already in format 2', async ({
  browser,
}) => {
  const documentId = newDocument();
  const bob = await newPerson(browser);
  await join(bob, documentId, 'bob', false, '&upgrade=1');
  await expect.poll(() => sharedFormat(bob)).toBe('2');
  const before = JSON.stringify(await sharedEntries(bob));
  const old = await newPerson(browser);
  await visit(old, documentId, 'old', { query: '&reads=1' });
  await expect.poll(() => STATE(old)).toMatch(NEWER_VERSION);
  await expect(old.getByTestId('pptx-editor')).toHaveCount(0);
  await old.waitForTimeout(2_000);
  expect(JSON.stringify(await sharedEntries(bob))).toBe(before);
});
