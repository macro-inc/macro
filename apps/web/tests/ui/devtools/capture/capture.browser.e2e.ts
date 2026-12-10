import { readFile } from 'node:fs/promises';
import { expect, type Page, test } from '@playwright/test';

const META = 4;
const FULL_SNAPSHOT = 2;

type SavedCapture = { version: number; rrweb: { type: number }[] };

/** The tab's own Record switch. The quick controls have a Record button too. */
const recordSwitch = (page: Page) =>
  page.getByRole('tabpanel').getByText('Record', { exact: true });

/** Opens the Capture tab. Nothing records yet. */
async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  await expect(page.getByRole('switch', { name: 'Record' })).not.toBeChecked();
}

/** Opens the Capture tab and turns Record on, as a user who opts in does. */
async function openRecording(page: Page) {
  await open(page);
  await recordSwitch(page).click();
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

test('records nothing, and loads no recorder, until Record is turned on', async ({
  page,
}) => {
  const recorderRequests: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('rrweb-record'))
      recorderRequests.push(request.url());
  });
  const mark = page.getByTestId('capture-recording-mark');
  const status = page.getByTestId('capture-recording-status');

  await open(page);
  await addText(page, 'added-before-opting-in');

  await expect(status).toContainText('Not recording');
  await expect(mark).toBeHidden();
  // Saving still works: the file has no recording.
  const before = await save(page, 'Save capture');
  expect(before.capture.rrweb).toEqual([]);
  expect(recorderRequests).toEqual([]);

  await recordSwitch(page).click();

  await expect(page.getByRole('switch', { name: 'Record' })).toBeChecked();
  await expect(status).toContainText('Recording this session');
  await expect(page.getByTestId('capture-buffer')).toContainText(
    /[1-9]\d* events/
  );
  expect(recorderRequests).toHaveLength(1);
  // The mark is in the tab strip, so another tab shows it too.
  await page.getByRole('tab', { name: 'Panel fixture' }).click();
  await expect(mark).toBeVisible();
  // The page still records while the panel shows a capture file.
  await page.evaluate(() => window.devtoolsFixture.openCapture('capture.json'));
  await expect(page.getByTestId('devtools-client-banner')).toBeVisible();
  await expect(mark).toBeVisible();
});

test('keeps recording on the next visit, until Record is turned off', async ({
  page,
}) => {
  const record = page.getByRole('switch', { name: 'Record' });
  const mark = page.getByTestId('capture-recording-mark');
  await openRecording(page);

  await page.reload();

  // The mark shows before the Capture tab is opened.
  await expect(mark).toBeVisible();
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  await expect(record).toBeChecked();
  await expect(page.getByTestId('capture-buffer')).toContainText(
    /[1-9]\d* events/
  );

  await recordSwitch(page).click();
  await expect(mark).toBeHidden();
  const recorderRequests: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('rrweb-record'))
      recorderRequests.push(request.url());
  });
  await page.reload();

  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  await expect(record).not.toBeChecked();
  await expect(page.getByTestId('capture-buffer')).toContainText(' 0 events');
  await expect(mark).toBeHidden();
  expect(recorderRequests).toEqual([]);
});

test('saves what the page showed, with typed text masked', async ({ page }) => {
  await openRecording(page);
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
  await openRecording(page);
  await addText(page, 'added-after-the-start');

  const saved = await save(page, 'Save snapshot');

  expect(saved.capture.rrweb.map((event) => event.type)).toEqual([
    META,
    FULL_SNAPSHOT,
  ]);
  expect(saved.text).toContain('added-after-the-start');
});

test('keeps the buffer, and adds nothing, after Record is turned off', async ({
  page,
}) => {
  await openRecording(page);
  await recordSwitch(page).click();
  await expect(page.getByRole('switch', { name: 'Record' })).not.toBeChecked();
  await addText(page, 'added-while-paused');

  // The buffer keeps what it recorded before the pause.
  const saved = await save(page, 'Save capture');
  expect(saved.capture.rrweb.length).toBeGreaterThan(1);
  expect(saved.text).not.toContain('added-while-paused');
});

test('records nothing on a private call page', async ({ page }) => {
  await openRecording(page);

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

test('records, saves, opens and replays a capture in the one tab', async ({
  page,
}) => {
  await open(page);
  // On the page before recording starts, so the first frame holds it.
  await addText(page, 'on-the-page-when-recording-starts');
  await recordSwitch(page).click();
  await expect(page.getByTestId('capture-buffer')).toContainText(
    /[1-9]\d* events/
  );
  const saved = await save(page, 'Save capture');

  await page.getByLabel('Capture file').setInputFiles({
    name: saved.name,
    mimeType: 'application/json',
    buffer: Buffer.from(saved.text),
  });

  // The tab that saved the file replays it: there is no other tab to go to.
  await expect(page.getByTestId('devtools-client-banner')).toContainText(
    `Showing ${saved.name}`
  );
  await expect(
    page.getByRole('tab', { name: 'Capture', exact: true })
  ).toHaveAttribute('aria-selected', 'true');
  await expect(
    page
      .getByTestId('replay-frame')
      .frameLocator('iframe')
      .getByText('on-the-page-when-recording-starts')
  ).toBeVisible();
  await expect(page.getByRole('tab', { name: 'Replay' })).toHaveCount(0);

  // Back on the page's own client, the tab records and saves again.
  await page.getByRole('button', { name: 'Back to live' }).click();
  await expect(page.getByRole('switch', { name: 'Record' })).toBeChecked();
  await expect(page.getByLabel('Capture file')).toBeAttached();
});
