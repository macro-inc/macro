import { expect, type Page, test } from '@playwright/test';

async function openFixture(page: Page, search = '') {
  await page.context().route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (
      url.hostname === 'localhost' &&
      !url.pathname.includes('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      await route.fulfill({ status: 401, body: '{}' });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto(
    `/src/lib/core/component/LexicalMarkdown/component/core/browser-test/image-toolbar.html${search}`
  );
  const editor = page.getByRole('textbox', { name: 'Document' });
  await expect(editor).toBeVisible({ timeout: 60_000 });
  await page.getByRole('button', { name: 'Insert image' }).click();
  const image = editor.getByRole('img', { name: 'Chart' });
  await expect(image).toBeVisible();
  return { editor, image };
}

type Box = { x: number; y: number; width: number; height: number };

function overlaps(a: Box, b: Box) {
  return (
    a.y < b.y + b.height &&
    b.y < a.y + a.height &&
    a.x < b.x + b.width &&
    b.x < a.x + a.width
  );
}

async function savedMarkdown(page: Page) {
  await page.getByRole('button', { name: 'Save' }).click();
  return (await page.getByTestId('saved-markdown').textContent()) ?? '';
}

test('the image toolbar aligns, crops, edits alt text and sizes an image', async ({
  page,
}, testInfo) => {
  test.skip(
    testInfo.project.name === 'mobile',
    'Phones get the toolbar without corner grips; covered on desktop.'
  );
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const { editor, image } = await openFixture(page);

  const toolbar = page.getByRole('toolbar', { name: 'Image' });
  await image.click();
  await expect(toolbar).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('toolbar.png') });

  // Alignment is a pressed state on the toolbar and is saved on the image.
  const frame = editor.locator('[data-image-frame]');
  const center = await frame.boundingBox();
  await toolbar.getByRole('button', { name: 'Right' }).click();
  await expect(toolbar.getByRole('button', { name: 'Right' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  const right = await frame.boundingBox();
  expect((right?.x ?? 0) > (center?.x ?? 0)).toBe(true);
  expect(await savedMarkdown(page)).toMatch(/"align":\s*"right"/);

  // Alt text: Enter saves the field.
  await image.click();
  await toolbar.getByRole('button', { name: 'Edit alt text' }).click();
  const altField = page.getByRole('textbox', { name: 'Alt text' });
  await expect(altField).toBeFocused();
  await altField.fill('Quarterly revenue chart');
  await page.screenshot({ path: testInfo.outputPath('alt-text.png') });
  await altField.press('Enter');
  await expect(
    editor.getByRole('img', { name: 'Quarterly revenue chart' })
  ).toBeVisible();

  // Crop: shrink from the bottom right with the keyboard, then apply.
  await editor.getByRole('img', { name: 'Quarterly revenue chart' }).click();
  await toolbar.getByRole('button', { name: 'Crop' }).click();
  const area = page.getByRole('group', { name: 'Crop area' });
  await expect(area).toBeFocused();
  for (let i = 0; i < 20; i++) await area.press('Shift+ArrowLeft');
  await page.screenshot({ path: testInfo.outputPath('crop.png') });
  await toolbar.getByRole('button', { name: 'Apply' }).click();
  await expect(area).toHaveCount(0);
  expect(await savedMarkdown(page)).toMatch(
    /"crop":\s*\{[^}]*"width":\s*0\.8[,}]/
  );

  // Overflow menu: set the size, then reset the crop.
  await editor.getByRole('img', { name: 'Quarterly revenue chart' }).click();
  await toolbar.getByRole('button', { name: 'More image actions' }).click();
  await page.getByRole('menuitem', { name: 'Set size' }).click();
  await page.getByRole('menuitem', { name: /Medium/ }).click();
  const column = await page
    .getByRole('textbox', { name: 'Document' })
    .boundingBox();
  await expect
    .poll(async () => (await frame.boundingBox())?.width ?? 0)
    .toBeLessThan((column?.width ?? 0) * 0.55);
  await editor.getByRole('img', { name: 'Quarterly revenue chart' }).click();
  await toolbar.getByRole('button', { name: 'More image actions' }).click();
  await page.screenshot({ path: testInfo.outputPath('overflow.png') });
  await page.getByRole('menuitem', { name: 'Reset crop' }).click();
  expect(await savedMarkdown(page)).not.toMatch(/"crop"/);

  // Delete from the menu.
  await editor.getByRole('img', { name: 'Quarterly revenue chart' }).click();
  await toolbar.getByRole('button', { name: 'More image actions' }).click();
  await page.getByRole('menuitem', { name: /Delete image/ }).click();
  await expect(editor.locator('[data-image-frame]')).toHaveCount(0);
  expect(errors).toEqual([]);
});

// Each kind of document opens on its own route.
for (const [kind, route] of [
  ['document', 'md'],
  ['task', 'task'],
] as const) {
  test(`the More menu copies a link to the image in an opened ${kind}`, async ({
    page,
  }) => {
    await page
      .context()
      .grantPermissions(['clipboard-read', 'clipboard-write']);
    const { image } = await openFixture(page, `?kind=${kind}`);
    const toolbar = page.getByRole('toolbar', { name: 'Image' });
    await image.click();
    await toolbar.getByRole('button', { name: 'More image actions' }).click();
    await page.getByRole('menuitem', { name: 'Copy link' }).click();
    // The id the editor keeps for the image node, from its serialized state.
    const imageNodeId = await page
      .getByRole('textbox', { name: 'Document' })
      .evaluate((root) => {
        type Serialized = {
          type: string;
          $?: { id?: string };
          children?: Serialized[];
        };
        const editor = Reflect.get(root, '__lexicalEditor');
        const state: { root: Serialized } = editor.getEditorState().toJSON();
        const find = (node: Serialized): string | undefined =>
          node.type === 'image'
            ? node.$?.id
            : node.children?.map(find).find(Boolean);
        return find(state.root);
      });
    expect(imageNodeId).toBeTruthy();
    await expect
      .poll(() => page.evaluate(() => navigator.clipboard.readText()))
      .toMatch(
        new RegExp(`/app/${route}/image-toolbar-doc\\?node_id=${imageNodeId}$`)
      );
  });
}

test('an excerpt under the editor keeps its images plain', async ({ page }) => {
  const { image } = await openFixture(page);
  await page.getByRole('button', { name: 'Save' }).click();
  const excerpt = page
    .getByTestId('excerpt')
    .getByRole('img', { name: 'Chart' });
  await expect(excerpt).toBeVisible();
  // The editor's image keeps room for its toolbar; the excerpt's doesn't.
  const marginTop = (img: typeof image) =>
    img.evaluate(
      (el) =>
        getComputedStyle(el.closest('[data-lexical-interactive]') ?? el)
          .marginTop
    );
  expect(await marginTop(image)).toBe('48px');
  expect(await marginTop(excerpt)).toBe('16px');
});

test('the alt text popover leaves the picture visible', async ({
  page,
}, testInfo) => {
  const { editor, image } = await openFixture(page);
  const toolbar = page.getByRole('toolbar', { name: 'Image' });
  // Inserting scrolls the picture into view; back at the top, the two
  // paragraphs above it leave the toolbar room there.
  await page.locator('main').evaluate((main) => main.scrollTo(0, 0));
  await image.click();
  const toolbarBox = await toolbar.boundingBox();
  const frameBox = await editor.locator('[data-image-frame]').boundingBox();
  expect((toolbarBox?.y ?? 0) + (toolbarBox?.height ?? 0)).toBeLessThanOrEqual(
    frameBox?.y ?? 0
  );
  await toolbar.getByRole('button', { name: 'Edit alt text' }).click();
  await expect(page.getByRole('textbox', { name: 'Alt text' })).toBeFocused();
  await page.screenshot({ path: testInfo.outputPath('alt-popover.png') });
  const popover = await page.locator('[data-image-alt]').boundingBox();
  const picture = await editor.locator('[data-image-frame]').boundingBox();
  if (!popover || !picture) throw new Error('popover or picture not laid out');
  expect(overlaps(popover, picture)).toBe(false);
});

test('the image toolbar leaves the paragraph above the image readable', async ({
  page,
}) => {
  const { editor, image } = await openFixture(page);
  await page.locator('main').evaluate((main) => main.scrollTo(0, 0));
  await image.click();
  const toolbar = await page
    .getByRole('toolbar', { name: 'Image' })
    .boundingBox();
  const paragraph = await editor
    .getByText('Text above the image.')
    .boundingBox();
  if (!toolbar || !paragraph) throw new Error('toolbar or text not laid out');
  expect(overlaps(toolbar, paragraph)).toBe(false);
});

test('the image toolbar is reachable from the keyboard', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== 'desktop', 'Keyboard path on desktop.');
  const { image, editor } = await openFixture(page);
  await image.click();
  const toolbar = page.getByRole('toolbar', { name: 'Image' });
  await expect(toolbar).toBeVisible();

  // Tab moves into the toolbar; Escape returns to the editor.
  await page.keyboard.press('Tab');
  await expect(toolbar.getByRole('button').first()).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(editor).toBeFocused();

  // Space opens the image larger.
  await page.keyboard.press('Space');
  const viewer = page.getByRole('dialog');
  await expect(viewer).toBeVisible();
  // The viewer takes Escape once its image is ready.
  await expect(async () => {
    await page.keyboard.press('Escape');
    await expect(viewer).toHaveCount(0, { timeout: 1000 });
  }).toPass();

  // A click outside the editor hides the toolbar.
  await image.click();
  await expect(toolbar).toBeVisible();
  await page.getByRole('heading', { name: 'Image toolbar' }).click();
  await expect(toolbar).toHaveCount(0);

  // A click into the text closes the alt field with the toolbar, and the
  // toolbar stays closed once the selection moves.
  await image.click();
  await toolbar.getByRole('button', { name: 'Edit alt text' }).click();
  await expect(page.getByRole('textbox', { name: 'Alt text' })).toBeFocused();
  await editor.getByText('Text above the image.').click();
  await expect(page.getByRole('textbox', { name: 'Alt text' })).toHaveCount(0);
  await expect(toolbar).toHaveCount(0);

  // Enter on Cancel cancels the crop rather than applying it.
  await image.click();
  await toolbar.getByRole('button', { name: 'Crop' }).click();
  const area = page.getByRole('group', { name: 'Crop area' });
  await expect(area).toBeFocused();
  await area.press('Shift+ArrowLeft');
  await toolbar.getByRole('button', { name: 'Cancel' }).focus();
  await page.keyboard.press('Enter');
  await expect(area).toHaveCount(0);
  expect(await savedMarkdown(page)).not.toMatch(/"crop"/);
});

test('a read-only image reaches its toolbar from the keyboard', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== 'desktop', 'Keyboard path on desktop.');
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const { image } = await openFixture(page);
  const toolbar = page.getByRole('toolbar', { name: 'Image' });

  // The document turns read-only after the image mounted, and back and forth.
  const lock = page.getByRole('button', { name: 'Make read-only' });
  const unlock = page.getByRole('button', { name: 'Make editable' });
  await lock.click();
  await unlock.click();
  await lock.click();
  await unlock.click();
  await lock.click();
  await expect(toolbar).toHaveCount(0);

  // Shift+Tab back from the button after the document lands on the image,
  // which shows the toolbar without editing actions.
  await page.getByRole('button', { name: 'Insert image' }).focus();
  await page.keyboard.press('Shift+Tab');
  const frame = page.getByRole('group', { name: 'Chart' });
  await expect(frame).toBeFocused();
  await expect(toolbar).toBeVisible();
  await expect(toolbar.getByRole('button', { name: 'Crop' })).toHaveCount(0);

  // Tab enters the toolbar, Escape returns to the image.
  await page.keyboard.press('Tab');
  await expect(toolbar.getByRole('button').first()).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(frame).toBeFocused();

  // Enter opens the image larger and closing it returns to the image;
  // leaving the image hides the toolbar.
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(async () => {
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0, { timeout: 1000 });
  }).toPass();
  await expect(frame).toBeFocused();
  await page.getByRole('heading', { name: 'Image toolbar' }).click();
  await expect(toolbar).toHaveCount(0);
  await expect(image).toBeVisible();
  expect(errors).toEqual([]);
});
