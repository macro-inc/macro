import { readFile } from 'node:fs/promises';
import { expect, type Page, test } from '@playwright/test';

const META = 4;
const FULL_SNAPSHOT = 2;

type SavedCapture = { version: number; rrweb: { type: number }[] };

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  // The recorder has taken its first full snapshot.
  await expect(page.getByTestId('capture-buffer')).toContainText(
    /[1-9]\d* events/
  );
}

/** Adds a paragraph to the page, outside the devtools window. */
async function addText(page: Page, text: string) {
  await page.evaluate((content) => {
    const paragraph = document.createElement('p');
    paragraph.textContent = content;
    document.body.append(paragraph);
  }, text);
}

/** Clicks a save button and reads the file it downloads. */
async function save(page: Page, button: 'Save capture' | 'Save snapshot') {
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: button }).click(),
  ]);
  const text = await readFile(await download.path(), 'utf8');
  const capture: SavedCapture = JSON.parse(text);
  return { name: download.suggestedFilename(), text, capture };
}

test('saves what the page showed, with typed text masked', async ({ page }) => {
  await open(page);
  await page.evaluate(() => {
    const input = document.createElement('input');
    input.setAttribute('aria-label', 'Typed');
    document.body.append(input);
  });
  await page.getByRole('textbox', { name: 'Typed' }).fill('typed-by-the-user');
  await addText(page, 'added-after-the-start');

  const saved = await save(page, 'Save capture');

  expect(saved.name).toMatch(/^macro-capture-\d{8}-\d{6}\.json$/);
  expect(saved.capture.version).toBe(1);
  expect(saved.capture.rrweb.slice(0, 2).map((event) => event.type)).toEqual([
    META,
    FULL_SNAPSHOT,
  ]);
  // The first full snapshot holds the page, the later change is an event.
  expect(saved.text).toContain('Save capture');
  expect(saved.text).toContain('added-after-the-start');
  expect(saved.text).not.toContain('typed-by-the-user');
});

test('saves the page as it is now as a still', async ({ page }) => {
  await open(page);
  await addText(page, 'added-after-the-start');

  const saved = await save(page, 'Save snapshot');

  expect(saved.capture.rrweb.map((event) => event.type)).toEqual([
    META,
    FULL_SNAPSHOT,
  ]);
  expect(saved.text).toContain('added-after-the-start');
});

test('records nothing while the Record switch is off', async ({ page }) => {
  await open(page);
  const record = page.getByRole('switch', { name: 'Record' });
  await expect(record).toBeChecked();

  await page.getByText('Record', { exact: true }).click();
  await expect(record).not.toBeChecked();
  await addText(page, 'added-while-paused');

  // The buffer keeps what it recorded before the pause.
  const saved = await save(page, 'Save capture');
  expect(saved.capture.rrweb.length).toBeGreaterThan(1);
  expect(saved.text).not.toContain('added-while-paused');
});

test('records nothing on a private call page', async ({ page }) => {
  await open(page);

  // As the router does it: the page shows first, its URL follows.
  await page.evaluate(async () => {
    const paragraph = document.createElement('p');
    paragraph.textContent = 'shown-in-the-call';
    document.body.append(paragraph);
    await Promise.resolve();
    window.location.hash = '#private-call';
  });
  // And on the way back the URL changes first, the page a moment later.
  await page.evaluate(() => {
    window.location.hash = '';
  });
  await addText(page, 'shown-after-the-call');
  await page.getByText('shown-in-the-call').evaluate((node) => node.remove());

  // Recording goes on, from a new full snapshot, once the URL has settled.
  await expect(async () => {
    await page.mouse.move(20, 20);
    await page.mouse.move(30, 30);
    const saved = await save(page, 'Save capture');
    expect(saved.text).toContain('shown-after-the-call');
    expect(saved.text).not.toContain('shown-in-the-call');
    expect(saved.text).not.toContain('private-call');
  }).toPass();
});

test('says so when the client has no recording', async ({ page }) => {
  await open(page);

  await page.evaluate(() => window.devtoolsFixture.openCapture('capture.json'));
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();

  await expect(
    page.getByText('This client has no session recording to show.')
  ).toBeVisible();
});
