import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
/** Slide 1's title (shape 2), in slide points. */
const TITLE = { x: 480, y: 226 };

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

async function selectTitle(page: Page) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const width = await page.evaluate(
    async () => (await window.pptxFixture.engine()?.outline())?.width ?? 0
  );
  const scale = box.width / width;
  await page.mouse.click(box.x + TITLE.x * scale, box.y + TITLE.y * scale);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

/** The font of the title's first run. */
function titleFont(page: Page) {
  return page.evaluate(async () => {
    const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
    return layout?.styles[0]?.runs[0]?.font;
  });
}

test('the font picker searches, and only picks a listed font', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  const before = await titleFont(page);
  const trigger = page.getByTestId('pptx-font-family');
  // Closed, it is a select, not a text box.
  await expect(trigger).toHaveRole('button');
  await expect(
    page.getByRole('textbox', { name: 'Font', exact: true })
  ).toHaveCount(0);

  await trigger.click();
  const search = page.getByTestId('pptx-font-search');
  await expect(search).toBeFocused();
  await expect(search).toHaveAttribute('placeholder', 'Search fonts');
  await expect(page.getByText('Theme fonts')).toBeVisible();
  await expect(page.getByText('All fonts')).toBeVisible();

  // Typing filters the list.
  await search.fill('geor');
  // Georgia is listed as drawn with a substitute.
  await expect(page.getByTestId('pptx-font-option')).toHaveText([/^Georgia/]);

  // A name nobody lists can't be committed.
  await search.fill('Not A Real Font');
  await expect(page.getByTestId('pptx-font-option')).toHaveCount(0);
  await expect(page.getByText('No fonts match')).toBeVisible();
  await search.press('Enter');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  expect(await titleFont(page)).toBe(before);
  // Closing hands the keyboard back to the slide, never to the page.
  await expect
    .poll(() => page.evaluate(() => document.activeElement === document.body))
    .toBe(false);

  // Tab closes the list without moving the selection to another shape.
  await trigger.click();
  await page.getByTestId('pptx-font-search').press('Tab');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  await expect(page.getByTestId('pptx-tab-shape-format')).toBeVisible();
  expect(
    await page.evaluate(() =>
      window.pptxFixture
        .engine()
        ?.outline()
        .then((d) => d.slides[0].shapes.length)
    )
  ).toBeGreaterThan(0);

  // Arrow keys and Enter pick from the list.
  await trigger.click();
  await page.getByTestId('pptx-font-search').fill('verdana');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  await expect.poll(() => titleFont(page)).toBe('Verdana');
  await expect(trigger).toContainText('Verdana');

  // Escape closes without picking.
  await trigger.click();
  await page.getByTestId('pptx-font-search').fill('georgia');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-font-list')).toBeHidden();
  expect(await titleFont(page)).toBe('Verdana');

  // The font just used is listed under Recently used, with a check.
  await trigger.click();
  await expect(page.getByText('Recently used')).toBeVisible();
  await expect(
    page.getByTestId('pptx-font-option').filter({ hasText: 'Verdana' }).first()
  ).toHaveAttribute('aria-selected', 'true');
});

test('the font size box steps through the standard sizes', async ({ page }) => {
  await open(page);
  await selectTitle(page);
  const size = page.getByTestId('pptx-font-size');
  await size.fill('20');
  await size.press('Enter');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(20);
  // Enter hands the keyboard back to the slide, as PowerPoint does.
  await expect(size).not.toBeFocused();
  // Fast steps go on from the size asked for last, not the one applied yet;
  // the field keeps the keyboard throughout.
  await size.focus();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(size).toBeFocused();
  await expect(size).toHaveValue('32');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(32);
  await page.keyboard.press('ArrowDown');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
        return layout?.styles[0]?.runs[0]?.size;
      })
    )
    .toBe(28);
  await page.getByRole('button', { name: 'Font sizes' }).click();
  await expect(
    page.getByTestId('pptx-font-size-option').filter({ hasText: /^28$/ })
  ).toHaveAttribute('aria-selected', 'true');
});

const INTER_WOFF2 = createRequire(import.meta.url).resolve(
  '@fontsource-variable/inter/files/inter-latin-wght-normal.woff2'
);
const CORS = { 'access-control-allow-origin': '*' };

/**
 * Answers Google Fonts offline: Inter's css2 stylesheet names one Latin
 * file, served from the local Inter package once `release` resolves; every
 * other family has no faces. `requested` lists the URLs asked for.
 */
async function serveGoogleFonts(page: Page, release = Promise.resolve()) {
  const requested: string[] = [];
  const latin = 'https://fonts.gstatic.com/s/inter/test-latin.woff2';
  await page.route('https://fonts.googleapis.com/**', (route) => {
    const url = route.request().url();
    requested.push(url);
    const css = new URL(url).searchParams.get('family')?.startsWith('Inter')
      ? `/* latin */
@font-face {
  font-family: 'Inter';
  font-style: normal;
  font-weight: 100 900;
  src: url(${latin}) format('woff2');
  unicode-range: U+0000-00FF, U+0131, U+2000-206F;
}`
      : '';
    return route.fulfill({ contentType: 'text/css', headers: CORS, body: css });
  });
  await page.route('https://fonts.gstatic.com/**', async (route) => {
    requested.push(route.request().url());
    await release;
    return route.fulfill({
      contentType: 'font/woff2',
      headers: CORS,
      body: readFileSync(INTER_WOFF2),
    });
  });
  return { requested, latin };
}

/** How the engine draws `family`. */
function resolveFont(page: Page, family: string) {
  return page.evaluate(
    async (family) =>
      (await window.pptxFixture.engine()?.fonts?.resolve([family]))?.[0],
    family
  );
}

test('a picked Google font downloads before it applies, and a deck naming it loads it on open', async ({
  page,
  browser,
}) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const google = await serveGoogleFonts(page, held);
  await page.goto(
    `/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0&googleFonts`
  );
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  // Not installed: drawn with the generic sans until downloaded.
  expect(await resolveFont(page, 'Inter')).toMatchObject({ kind: 'fallback' });

  await selectTitle(page);
  const before = await titleFont(page);
  await page.getByTestId('pptx-font-family').click();
  await page.getByTestId('pptx-font-search').fill('inter');
  await page
    .getByTestId('pptx-font-option')
    .filter({ hasText: /^Inter$/ })
    .click();
  // The file is being downloaded: the title keeps its font meanwhile.
  await expect.poll(() => google.requested).toContain(google.latin);
  expect(await titleFont(page)).toBe(before);
  release();
  await expect.poll(() => titleFont(page)).toBe('Inter');
  expect(await resolveFont(page, 'Inter')).toEqual({
    family: 'Inter',
    kind: 'exact',
  });

  // A deck that names Inter downloads it as it opens.
  await page.getByTestId('pptx-save-state').click();
  await expect
    .poll(() => page.evaluate(() => window.pptxFixture.saves()))
    .toBe(1);
  const bytes = await page.evaluate(() =>
    Array.from(window.pptxFixture.saved() ?? [])
  );
  const context = await browser.newContext();
  try {
    const other = await context.newPage();
    const opened = await serveGoogleFonts(other);
    await other.goto('/?googleFonts');
    await other.getByTestId('fixture-open').setInputFiles({
      name: 'inter.pptx',
      mimeType:
        'application/vnd.openxmlformats-officedocument.presentationml.presentation',
      buffer: Buffer.from(bytes),
    });
    await expect(other.getByText('inter.pptx', { exact: true })).toBeVisible();
    await expect(other.getByTestId('pptx-editor')).toBeVisible();
    await expect.poll(() => opened.requested).toContain(opened.latin);
    await expect
      .poll(() => resolveFont(other, 'Inter'))
      .toEqual({ family: 'Inter', kind: 'exact' });
  } finally {
    await context.close();
  }
});
