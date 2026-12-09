import { expect, type Page, test } from '@playwright/test';
import { LATE_SPAN, spanEvent, VIEW_TRACE } from './fixture';

const traces = (page: Page) =>
  page.getByRole('list', { name: 'Traces' }).getByRole('listitem');
const spans = (page: Page) =>
  page.getByRole('tree', { name: 'Spans' }).getByRole('treeitem');

/** Reports a span that ends late in the `cache.write` trace. */
async function emit(page: Page) {
  // As text: Playwright cannot type an argument as recursive as `Json`.
  await page.evaluate(
    (event) => window.devtoolsFixture.emit(JSON.parse(event)),
    JSON.stringify(spanEvent(100, LATE_SPAN))
  );
}

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Traces' }).click();
  await expect(traces(page)).toHaveCount(2);
}

test('groups spans into traces, newest first, and adds a live span to its trace', async ({
  page,
}) => {
  await open(page);

  // Each trace shows its root span's name, though the root ended last.
  const [write, view] = [traces(page).nth(0), traces(page).nth(1)];
  await expect(write).toContainText('cache.write');
  await expect(write).toContainText('1 span');
  await expect(write.getByRole('img', { name: 'A span failed' })).toBeVisible();
  await expect(view).toContainText('view.document');
  await expect(view).toContainText('4 spans');
  await expect(view).toContainText('100 ms');
  await expect(view.getByRole('img', { name: 'A span failed' })).toHaveCount(0);

  await emit(page);
  await expect(write).toContainText('2 spans');
  await expect(traces(page)).toHaveCount(2);
});

test('finds a trace by the name of any of its spans', async ({ page }) => {
  await open(page);

  await page
    .getByRole('searchbox', { name: 'Search traces' })
    .fill('DOC.PARSE');

  await expect(page.getByTestId('devtools-trace-count')).toHaveText('1 of 2');
  await expect(traces(page)).toContainText(['view.document']);
});

test('draws a trace as a waterfall with children nested under their parent', async ({
  page,
}) => {
  await open(page);
  await traces(page).filter({ hasText: 'view.document' }).click();

  // Depth first, siblings by start: not the order the spans ended in.
  await expect(spans(page)).toContainText([
    'view.document',
    'doc.load',
    'doc.parse',
    'http GET /documents',
  ]);
  const levels = await spans(page).evaluateAll((rows) =>
    rows.map((row) => row.getAttribute('aria-level'))
  );
  expect(levels).toEqual(['1', '2', '3', '2']);

  // `doc.load` runs from 10 ms to 35 ms of the trace's 100 ms.
  const track = await spans(page)
    .nth(0)
    .getByTestId('devtools-span-bar')
    .boundingBox();
  const bar = await spans(page)
    .nth(1)
    .getByTestId('devtools-span-bar')
    .boundingBox();
  if (!track || !bar) throw new Error('a span bar is not rendered');
  expect((bar.x - track.x) / track.width).toBeCloseTo(0.1, 2);
  expect(bar.width / track.width).toBeCloseTo(0.25, 2);
});

test('keeps a span row in place when its trace gains a span', async ({
  page,
}) => {
  await open(page);
  await traces(page).filter({ hasText: 'cache.write' }).click();
  await spans(page).filter({ hasText: 'cache.write' }).click();

  await emit(page);

  await expect(spans(page)).toContainText(['cache.write', 'cache.flush']);
  // The same element, not a new one: it still has the focus.
  await expect(spans(page).nth(0)).toBeFocused();
  await expect(page.getByTestId('devtools-span-detail')).toContainText(
    'cache.write'
  );
});

test('shows the selected span’s attributes and events, and copies the trace id', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await open(page);
  await traces(page).filter({ hasText: 'view.document' }).click();
  const detail = page.getByTestId('devtools-span-detail');
  await expect(detail).toHaveCount(0);

  await spans(page).filter({ hasText: 'doc.load' }).click();

  await expect(detail).toContainText('"doc.bytes": 512');
  await expect(detail).toContainText('"doc.kind": "md"');
  // The events tree shows one event, closed.
  await detail.getByRole('button', { name: '0: {3}' }).click();
  await expect(detail).toContainText('"name": "doc.parsed"');

  await page.getByRole('button', { name: 'Copy trace id' }).click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    VIEW_TRACE
  );
});

test('says whether export is on and which sampling class is dropped', async ({
  page,
}) => {
  await open(page);

  const panel = page.getByRole('tabpanel');
  await expect(panel).toContainText('Export is on.');
  await expect(panel).toContainText('perf: 5%, dropped');
  await expect(panel).toContainText('always: 100%, kept');
});
