import { expect, type Page, test } from '@playwright/test';

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await expect(page.getByTestId('floating-window')).toBeVisible();
}

function viewport(page: Page) {
  const size = page.viewportSize();
  if (!size) throw new Error('The page has no fixed viewport.');
  return size;
}

async function windowBox(page: Page) {
  const box = await page.getByTestId('floating-window').boundingBox();
  if (!box) throw new Error('The devtools window is not on the page.');
  return box;
}

/** Presses the middle of a handle, moves the pointer by (dx, dy), releases. */
async function drag(page: Page, testId: string, dx: number, dy: number) {
  const box = await page.getByTestId(testId).boundingBox();
  if (!box) throw new Error(`${testId} is not on the page.`);
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;

  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 4 });
  await page.mouse.up();
}

test('drags by its header and stops at the viewport edge', async ({ page }) => {
  await open(page);
  const start = await windowBox(page);

  await drag(page, 'floating-window-title', 120, 60);
  expect(await windowBox(page)).toEqual({
    ...start,
    x: start.x + 120,
    y: start.y + 60,
  });

  await drag(page, 'floating-window-title', -5000, -5000);
  expect(await windowBox(page)).toEqual({ ...start, x: 0, y: 0 });

  await drag(page, 'floating-window-title', 5000, 5000);
  expect(await windowBox(page)).toEqual({
    ...start,
    x: viewport(page).width - start.width,
    y: viewport(page).height - start.height,
  });
});

test('resizes from an edge and a corner, down to a minimum', async ({
  page,
}) => {
  await open(page);
  const start = await windowBox(page);

  await drag(page, 'floating-window-grip-e', 80, 0);
  expect(await windowBox(page)).toEqual({ ...start, width: start.width + 80 });

  await drag(page, 'floating-window-grip-nw', -30, -20);
  expect(await windowBox(page)).toEqual({
    x: start.x - 30,
    y: start.y - 20,
    width: start.width + 110,
    height: start.height + 20,
  });

  // The left edge stops at the minimum width; the right edge stays put.
  await drag(page, 'floating-window-grip-w', 5000, 0);
  const narrow = await windowBox(page);
  expect(narrow.width).toBe(320);
  expect(narrow.x + narrow.width).toBe(start.x + start.width + 80);

  // The bottom right corner stops at the viewport; the top left stays put.
  await drag(page, 'floating-window-grip-se', 5000, 5000);
  const wide = await windowBox(page);
  expect(wide.x).toBe(narrow.x);
  expect(wide.y).toBe(narrow.y);
  expect(wide.x + wide.width).toBe(viewport(page).width);
  expect(wide.y + wide.height).toBe(viewport(page).height);
});

test('minimizes to a pill and opens again in place', async ({ page }) => {
  await open(page);
  const start = await windowBox(page);

  await page.getByRole('button', { name: 'Minimize' }).click();
  await expect(page.getByTestId('floating-window')).toBeHidden();

  await page.getByTestId('floating-window-pill').click();
  expect(await windowBox(page)).toEqual(start);
});

/** Minimizes the window and gives the pill it leaves. */
async function minimize(page: Page) {
  await page.getByRole('button', { name: 'Minimize' }).click();
  const pill = page.getByTestId('floating-window-pill');
  await expect(pill).toBeVisible();
  return pill;
}

/** The pill with its quick controls: the bar that stays inside the viewport. */
async function pillBox(page: Page) {
  const bar = page.getByTestId('floating-window-pill').locator('..');
  // The bar has its full width once the quick controls have loaded.
  await expect(bar.getByRole('button', { name: 'Record' })).toBeVisible();
  const box = await bar.boundingBox();
  if (!box) throw new Error('The pill is not on the page.');
  return box;
}

/** The pill's top left corner. */
async function pillPlace(page: Page) {
  const { x, y } = await pillBox(page);
  return { x, y };
}

test('drags the pill to a place of its own without opening the window', async ({
  page,
}) => {
  await open(page);
  const windowStart = await windowBox(page);
  const pill = await minimize(page);
  // Until its first drag the pill sits at the window's corner.
  const start = await pillPlace(page);
  expect(start).toEqual({ x: windowStart.x, y: windowStart.y });

  await drag(page, 'floating-window-pill', 300, 200);
  const moved = { x: start.x + 300, y: start.y + 200 };
  expect(await pillPlace(page)).toEqual(moved);
  await expect(page.getByTestId('floating-window')).toBeHidden();

  // A click opens the window where it was, and the pill keeps its own place.
  await pill.click();
  expect(await windowBox(page)).toEqual(windowStart);
  await minimize(page);
  expect(await pillPlace(page)).toEqual(moved);
});

test('opens from the pill on a press that barely moves, and from the keyboard', async ({
  page,
}) => {
  await open(page);
  await minimize(page);
  await drag(page, 'floating-window-pill', 300, 200);
  const moved = await pillPlace(page);

  await drag(page, 'floating-window-pill', 2, 1);
  await expect(page.getByTestId('floating-window')).toBeVisible();

  const pill = await minimize(page);
  expect(await pillPlace(page)).toEqual(moved);
  // Minimize left the page with the click, so Tab starts from the top.
  await page.keyboard.press('Tab');
  await expect(pill).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('floating-window')).toBeVisible();
});

test('keeps the pill clear of the edges, also when the viewport shrinks', async ({
  page,
}) => {
  await open(page);
  await minimize(page);
  const size = await pillBox(page);
  const full = viewport(page);

  await drag(page, 'floating-window-pill', -5000, -5000);
  expect(await pillPlace(page)).toEqual({ x: 8, y: 8 });

  await drag(page, 'floating-window-pill', 5000, 5000);
  const corner = await pillPlace(page);
  expect(corner.x + size.width).toBeCloseTo(full.width - 8);
  expect(corner.y + size.height).toBeCloseTo(full.height - 8);

  await page.setViewportSize({ width: 600, height: 400 });
  await expect
    .poll(async () => (await pillPlace(page)).x + size.width)
    .toBeCloseTo(600 - 8);
  expect((await pillPlace(page)).y + size.height).toBeCloseTo(400 - 8);

  // The place the user chose comes back with the room for it.
  await page.setViewportSize(full);
  await expect.poll(() => pillPlace(page)).toEqual(corner);
});

test('keeps the pill where it was dragged across a reload', async ({
  page,
}) => {
  await open(page);
  await minimize(page);
  await drag(page, 'floating-window-pill', 300, 200);
  const moved = await pillPlace(page);

  await page.reload();
  await expect(page.getByTestId('floating-window-pill')).toBeVisible();
  expect(await pillPlace(page)).toEqual(moved);
  await expect(page.getByTestId('floating-window')).toBeHidden();
});

test('closes from the corner of Close that the resize grip reaches', async ({
  page,
}) => {
  await open(page);

  const close = page.getByRole('button', { name: 'Close' });
  const box = await close.boundingBox();
  if (!box) throw new Error('Close is not on the page.');
  // Inside the round button, and inside the corner grip's square.
  await page.mouse.click(box.x + box.width - 6, box.y + 4);

  await expect(page.getByTestId('floating-window')).toBeHidden();
});

test('keeps its place and size across a reload', async ({ page }) => {
  await open(page);
  await drag(page, 'floating-window-title', 200, 100);
  await drag(page, 'floating-window-grip-se', -100, 50);
  const moved = await windowBox(page);

  await page.reload();
  await expect(page.getByTestId('floating-window')).toBeVisible();
  expect(await windowBox(page)).toEqual(moved);
});

test('gives a source with no tab definition the generic tab', async ({
  page,
}) => {
  await open(page);

  await page.getByRole('tab', { name: 'Panel fixture' }).click();
  await expect(page.getByRole('tabpanel')).toContainText(
    '"note": "from the panel fixture"'
  );
});

test('shows a banner for an opened client until Back to live', async ({
  page,
}) => {
  await open(page);
  const banner = page.getByTestId('devtools-client-banner');
  const liveTab = page.getByRole('tab', { name: 'Panel fixture' });
  await expect(liveTab).toBeVisible();
  await expect(banner).toBeHidden();

  await page.evaluate(() => window.devtoolsFixture.openCapture('capture.json'));
  await expect(banner).toContainText('capture.json');
  await page.getByRole('tab', { name: 'Captured source' }).click();
  await expect(page.getByRole('tabpanel')).toContainText('"from": "capture"');
  await expect(liveTab).toBeHidden();

  await banner.getByRole('button', { name: 'Back to live' }).click();
  await expect(banner).toBeHidden();
  await liveTab.click();
  await expect(page.getByRole('tabpanel')).toContainText(
    '"note": "from the panel fixture"'
  );
});
