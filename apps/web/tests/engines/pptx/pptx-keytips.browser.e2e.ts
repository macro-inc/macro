import { expect, type Page, test } from '@playwright/test';

/** PowerPoint's KeyTips: Alt (or F10), then the letters on the ribbon. */

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

async function selectTitle(page: Page) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const width = await page.evaluate(
    async () => (await window.pptxFixture.engine()?.outline())?.width ?? 960
  );
  const scale = box.width / width;
  await page.mouse.click(box.x + 480 * scale, box.y + 226 * scale);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

const keytip = (page: Page, tip: string) =>
  page.locator(`[data-keytip="${tip}"]`);
const level = (page: Page) => page.getByTestId('pptx-keytips');

test('Alt shows the tabs, and a tab letter opens its commands', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-stage').focus();
  await page.keyboard.press('Alt');
  await expect(level(page)).toHaveAttribute('data-level', 'tabs');
  for (const tip of ['H', 'N', 'G', 'K', 'A', 'S', 'R', 'W'])
    await expect(keytip(page, tip)).toBeVisible();

  await page.keyboard.press('n');
  await expect(page.getByTestId('pptx-tab-insert')).toHaveAttribute(
    'aria-selected',
    'true'
  );
  await expect(level(page)).toHaveAttribute('data-level', 'commands');
  // Insert ▸ Table keeps PowerPoint's T.
  await expect(keytip(page, 'T')).toBeVisible();
});

test('a command runs on its letter, and two letters reach a field', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  const bold = () =>
    page.evaluate(
      async () =>
        (await window.pptxFixture.engine()?.textLayout(0, 2))?.styles[0]
          ?.runs[0]?.bold
    );
  const before = await bold();
  // Alt, H, 1: Home ▸ Bold.
  await page.keyboard.press('Alt');
  await page.keyboard.press('h');
  await page.keyboard.press('1');
  await expect.poll(bold).toBe(!before);
  await expect(level(page)).toHaveCount(0);

  // Alt, H, F narrows to the F KeyTips; S reaches the font size box.
  await page.keyboard.press('Alt');
  await page.keyboard.press('h');
  await page.keyboard.press('f');
  await expect(keytip(page, 'FS')).toBeVisible();
  await expect(keytip(page, 'V')).toHaveCount(0);
  await page.keyboard.press('s');
  await expect(page.getByTestId('pptx-font-size')).toBeFocused();
});

test('a command that opens a menu shows the menu’s KeyTips', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-stage').focus();
  await page.keyboard.press('Alt');
  await page.keyboard.press('n');
  await page.keyboard.press('s');
  await page.keyboard.press('h');
  await expect(page.locator('[data-ribbon-menu]').first()).toBeVisible();
  await expect(level(page)).toHaveAttribute('data-level', 'menu');
  await expect(page.locator('[data-keytip]').first()).toBeVisible();
});

test('Escape goes back a level; letters never reach the slide', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  const title = () =>
    page.evaluate(
      async () =>
        (await window.pptxFixture.engine()?.textLayout(0, 2))?.paragraphs[0]
    );
  const before = await title();
  await page.keyboard.press('F10');
  await expect(level(page)).toHaveAttribute('data-level', 'tabs');
  await page.keyboard.press('h');
  await expect(level(page)).toHaveAttribute('data-level', 'commands');
  // No Home KeyTip is Q: nothing happens, and the title is not replaced.
  await page.keyboard.press('q');
  await page.keyboard.press('Escape');
  await expect(level(page)).toHaveAttribute('data-level', 'tabs');
  await page.keyboard.press('Escape');
  await expect(level(page)).toHaveCount(0);
  expect(await title()).toBe(before);

  // Another Alt tap puts them away, and so does a click.
  await page.keyboard.press('Alt');
  await expect(level(page)).toBeVisible();
  await page.keyboard.press('Alt');
  await expect(level(page)).toHaveCount(0);
  await page.keyboard.press('Alt');
  await page.getByTestId('pptx-stage').click({ position: { x: 5, y: 5 } });
  await expect(level(page)).toHaveCount(0);
});

test('Alt held for a click, or with a shortcut, shows no KeyTips', async ({
  page,
}) => {
  await open(page);
  await selectTitle(page);
  // Alt-drag (free moves, symmetric crops) ends with no KeyTips up.
  await page.keyboard.down('Alt');
  await page.getByTestId('pptx-stage').click({ position: { x: 5, y: 5 } });
  await page.keyboard.up('Alt');
  await expect(level(page)).toHaveCount(0);

  // A shortcut pressed while they show puts them away and still runs.
  await page.keyboard.press('Alt');
  await expect(level(page)).toBeVisible();
  await page.keyboard.press('ControlOrMeta+f');
  await expect(level(page)).toHaveCount(0);
  await expect(page.getByTestId('pptx-find')).toBeVisible();
});
