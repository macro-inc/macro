import { expect, type Locator, type Page, test } from '@playwright/test';

type Box = { x: number; y: number; width: number; height: number };

async function box(locator: Locator): Promise<Box> {
  const bounds = await locator.boundingBox();
  if (!bounds) throw new Error('not rendered');
  return bounds;
}

/**
 * The page as rendered, read back pixel by pixel. `at` gives how far a point
 * sits from the page's own color, in 0–255 steps of the red channel, so lines
 * compare as a reader sees them, with every layer beneath them composited.
 */
async function rendered(page: Page) {
  const shot = (await page.screenshot()).toString('base64');
  const { width, scale, reds } = await page.evaluate(async (png) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) throw new Error('no 2d context');
    context.drawImage(image, 0, 0);
    const data = context.getImageData(0, 0, image.width, image.height).data;
    return {
      width: image.width,
      scale: image.width / window.innerWidth,
      reds: Array.from({ length: data.length / 4 }, (_, i) => data[i * 4]),
    };
  }, shot);
  const red = (x: number, y: number) =>
    reds[Math.floor(y * scale) * width + Math.floor(x * scale)];
  // The page around the table, left of it.
  const ground = red(4, 4);
  return {
    at: (x: number, y: number) => Math.abs(red(x, y) - ground),
    /** Each 1px line a vertical scan crosses, by its distance from `top`. */
    lines(x: number, top: number, bottom: number) {
      const found: number[] = [];
      for (let y = Math.ceil(top); y < bottom; y++) {
        const value = Math.abs(red(x, y) - ground);
        const above = Math.abs(red(x, y - 1) - ground);
        const below = Math.abs(red(x, y + 1) - ground);
        if (value > above && value > below - 1) found.push(y - Math.ceil(top));
      }
      return found;
    },
  };
}

function open(page: Page, query: string) {
  return page.goto(
    `/src/features/database/browser-test/grid.html?mode=compact&${query}`
  );
}

for (const theme of ['light', 'dark'] as const) {
  test(`a compact table stands apart from the page in ${theme}`, async ({
    page,
  }) => {
    await open(page, `rows=3&theme=${theme}`);
    const grid = page.getByRole('grid', { name: 'Tasks' });
    await expect(grid).toBeVisible();
    await page.evaluate(() => document.fonts.ready);

    const frame = await box(grid.locator('xpath=..'));
    const header = await box(grid.getByRole('row').first());
    const row = await box(page.locator('[data-grid-row-id="row-0"]'));
    const title = await box(
      page.getByRole('columnheader', { name: 'Title', exact: true })
    );
    const pixels = await rendered(page);
    // Points in the middle of each line, away from where lines cross.
    const inRow = row.y + row.height / 2;
    const inTitle = title.x + title.width / 2;
    const lines = {
      frame: pixels.at(frame.x, inRow),
      rowRule: pixels.at(inTitle, row.y + row.height - 1),
      columnLine: pixels.at(title.x + title.width - 1, inRow),
    };

    // Lines a reader can see in both themes, all of one weight.
    expect(lines.frame).toBeGreaterThanOrEqual(15);
    expect(lines).toEqual({
      frame: lines.frame,
      rowRule: lines.frame,
      columnLine: lines.frame,
    });
    // The header row is filled, so it reads apart from the records, and its
    // rule is at least as strong as the lines below it.
    expect(
      pixels.at(inTitle, header.y + header.height / 2)
    ).toBeGreaterThanOrEqual(6);
    expect(
      pixels.at(inTitle, header.y + header.height - 1)
    ).toBeGreaterThanOrEqual(lines.frame);
  });
}

for (const editable of [true, false]) {
  test(`an empty compact table ${editable ? 'you can edit' : 'you can only read'} keeps evenly spaced single lines`, async ({
    page,
  }) => {
    await open(page, `rows=0&theme=dark${editable ? '' : '&readonly'}`);
    const grid = page.getByRole('grid', { name: 'Tasks' });
    await expect(grid).toBeVisible();

    const frame = await box(grid.locator('xpath=..'));
    const header = await box(grid.getByRole('row').first());
    const title = await box(
      page.getByRole('columnheader', { name: 'Title', exact: true })
    );
    const pixels = await rendered(page);
    const top = header.y + header.height - 1;
    // Under the header: three blank rows of 36px, each closed by one line,
    // the last by the frame just outside it. A doubled line would shift every
    // line after it by 1px. Scan right of the "New row" label.
    expect(
      pixels.lines(title.x + title.width - 12, top, frame.y + frame.height)
    ).toEqual([0, 36, 72, 109]);
  });
}
