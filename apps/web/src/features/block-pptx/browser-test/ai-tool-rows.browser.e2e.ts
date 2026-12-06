import { expect, type Page, test } from '@playwright/test';

const DOCUMENT = '019fd3b9-3c6c-7c05-89c2-a27f01218140';

/** A slide-shaped PNG of `width`×`height` with `label` on it. */
async function slidePng(
  page: Page,
  width: number,
  height: number,
  label: string
): Promise<Buffer> {
  const base64 = await page.evaluate(
    async ({ width, height, label }) => {
      const canvas = new OffscreenCanvas(width, height);
      const context = canvas.getContext('2d');
      if (!context) throw new Error('no 2d context');
      context.fillStyle = '#ffffff';
      context.fillRect(0, 0, width, height);
      context.fillStyle = '#1f4e79';
      context.font = '64px sans-serif';
      context.fillText(label, 80, 160);
      const bytes = new Uint8Array(
        await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer()
      );
      let binary = '';
      for (const byte of bytes) binary += String.fromCharCode(byte);
      return btoa(binary);
    },
    { width, height, label }
  );
  return Buffer.from(base64, 'base64');
}

test('presentation tool rows show the stored slide renders, loaded from the deck render route', async ({
  page,
}) => {
  await page.goto('/ai-tool-rows.html');
  const pngs = {
    'render-2': await slidePng(page, 1568, 882, 'Slide 2'),
    'render-3456': await slidePng(page, 1568, 898, 'Slides 3-6'),
  };
  const requested: string[] = [];
  // Every image fetch the page makes, mocked or not: none may go elsewhere.
  const fetchedImages: string[] = [];
  page.on('request', (request) => {
    if (['fetch', 'xhr', 'image'].includes(request.resourceType()))
      fetchedImages.push(new URL(request.url()).pathname);
  });
  await page.route('**/presentation/renders/**', async (route) => {
    const url = new URL(route.request().url());
    requested.push(url.pathname);
    const fileId = url.pathname.split('/').pop() as keyof typeof pngs;
    const body = pngs[fileId];
    await (body
      ? route.fulfill({ status: 200, contentType: 'image/png', body })
      : route.fulfill({ status: 404 }));
  });

  const renderRow = page.locator('[data-tool-row="render"]');
  // The dev server transforms the app's modules on first load.
  await expect(renderRow).toContainText('Slides 2, 3, 4, 5, 6', {
    timeout: 30_000,
  });
  await renderRow.getByText('Slides 2, 3, 4, 5, 6').click();
  const single = renderRow.getByAltText('Slide 2', { exact: true });
  const sheet = renderRow.getByAltText('Slides 3, 4, 5, 6');
  await expect(single).toBeVisible();
  await expect(sheet).toBeVisible();
  for (const image of [single, sheet]) {
    await expect(image).toHaveJSProperty('naturalWidth', 1568);
  }

  const editRow = page.locator('[data-tool-row="edit"]');
  await editRow.getByText('1 change saved').click();
  await expect(editRow.getByAltText('Slide 2', { exact: true })).toBeVisible();
  await expect(editRow).toContainText('Slide 2 (id 257)');

  // Only the deck's access-checked render route, never a public file link.
  expect(fetchedImages.filter((path) => path.startsWith('/file/'))).toEqual([]);
  expect([...new Set(requested)].sort()).toEqual([
    expect.stringMatching(
      new RegExp(`/documents/${DOCUMENT}/presentation/renders/render-2$`)
    ),
    expect.stringMatching(
      new RegExp(`/documents/${DOCUMENT}/presentation/renders/render-3456$`)
    ),
  ]);
  // The fixture page does not scroll: show both expanded rows whole.
  await page.setViewportSize({ width: 1440, height: 2000 });
  for (const [row, name] of [
    [renderRow, 'render-presentation-row.png'],
    [editRow, 'edit-presentation-row.png'],
  ] as const) {
    await row.screenshot({ path: test.info().outputPath(name) });
  }
});

test('an edit saved without a preview shows its changes, and a render that fails to load says so and retries', async ({
  page,
}) => {
  await page.goto('/ai-tool-rows.html');
  const slide7 = await slidePng(page, 1568, 882, 'Slide 7');
  const requested: string[] = [];
  let available = false;
  await page.route('**/presentation/renders/**', async (route) => {
    const fileId = new URL(route.request().url()).pathname.split('/').pop();
    requested.push(fileId ?? '');
    await (fileId === 'render-7' && available
      ? route.fulfill({ status: 200, contentType: 'image/png', body: slide7 })
      : route.fulfill({ status: 404 }));
  });

  // The edit was saved but its preview could not be rendered: the row
  // reports the change, with no image and no request for one.
  const editRow = page.locator('[data-tool-row="edit-no-preview"]');
  await expect(editRow).toContainText('1 change saved', { timeout: 30_000 });
  await editRow.getByText('1 change saved').click();
  await expect(editRow).toContainText('Slide 4 (id 259)');
  await expect(editRow.locator('img')).toHaveCount(0);

  // A stored render the route can't serve shows no broken image.
  const renderRow = page.locator('[data-tool-row="render-unavailable"]');
  await renderRow.getByText('Slide 7', { exact: true }).click();
  await expect(renderRow).toContainText("Couldn't load Slide 7.");
  await expect(renderRow.locator('img')).toHaveCount(0);
  // Retry loads it once it can be served.
  available = true;
  await renderRow.getByRole('button', { name: 'Retry' }).click();
  const image = renderRow.getByAltText('Slide 7', { exact: true });
  await expect(image).toBeVisible();
  await expect(image).toHaveJSProperty('naturalWidth', 1568);
  expect(requested).toEqual(['render-7', 'render-7']);
});
