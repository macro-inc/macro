import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type Page, test } from '@playwright/test';
import { strFromU8, unzipSync } from 'fflate';

async function menu(page: Page, name: string, item: string) {
  await page.getByRole('button', { name, exact: true }).click();
  await page.getByRole('menuitem', { name: item, exact: true }).click();
}

test.beforeEach(async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('[data-address="B4"]')).toHaveText('30');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Import', exact: true }).click();
  await (await chooser).setFiles(
    fileURLToPath(
      new URL('../core/xlsx-fixtures/drawings.xlsx', import.meta.url)
    )
  );
  await page.getByRole('button', { name: 'Import workbook' }).click();
  await page.getByRole('tab', { name: 'Sales', exact: true }).click();
});

test('imported charts and images draw over their cells and follow edits', async ({
  page,
}) => {
  const chart = page.getByRole('figure', { name: 'Chart: Revenue and costs' });
  await expect(chart).toBeVisible();
  // Two series of six months.
  await expect(chart.locator('rect title')).toHaveCount(12);
  await expect(
    page.getByRole('figure', { name: 'Chart: Share by region' }).locator('path')
  ).toHaveCount(4);
  await expect(
    page.getByRole('figure', { name: 'Picture' }).locator('img')
  ).toHaveAttribute('src', /^data:image\/png;base64,/);
  // The chart sits over columns I to P, from row 2.
  const box = await chart.boundingBox();
  const corner = await page.locator('[data-address="I2"]').boundingBox();
  expect(box?.x).toBeCloseTo(corner?.x ?? 0, 0);
  expect(box?.y).toBeCloseTo(corner?.y ?? 0, 0);

  await page.locator('[data-address="B2"]').dblclick();
  const input = page.getByRole('textbox', { name: 'Edit B2', exact: true });
  await input.fill('5000');
  await input.press('Enter');
  await expect(
    chart.locator('title', { hasText: 'Revenue · Jan: 5,000' })
  ).toHaveCount(1);
});

test('a selected drawing deletes with Delete and returns with undo', async ({
  page,
}) => {
  const chart = page.getByRole('figure', { name: 'Chart: Profit' });
  await chart.click();
  await expect(chart).toBeFocused();
  await chart.press('Delete');
  await expect(chart).toHaveCount(0);
  const grid = page.getByRole('grid', { name: 'Spreadsheet' });
  await expect(grid).toBeFocused();
  await grid.press('ControlOrMeta+z');
  await expect(chart).toBeVisible();
  // Escape returns to the cells without deleting.
  await chart.click();
  await chart.press('Escape');
  await expect(grid).toBeFocused();
  await expect(chart).toBeVisible();
});

test('downloads keep the charts and images', async ({ page }) => {
  const downloaded = page.waitForEvent('download');
  await menu(page, 'Download', 'Download as Excel (.xlsx)');
  const path = await (await downloaded).path();
  if (!path) throw new Error('Workbook download missing');
  const files = unzipSync(new Uint8Array(readFileSync(path)));
  const charts = Object.keys(files).filter((name) =>
    name.startsWith('xl/charts/')
  );
  expect(charts).toHaveLength(8);
  expect(Object.keys(files)).toContain('xl/media/image1.png');
  const sales = Object.entries(files).find(
    ([name, bytes]) =>
      name.startsWith('xl/charts/') &&
      strFromU8(bytes).includes('<a:t>Revenue and costs</a:t>')
  );
  expect(sales && strFromU8(sales[1])).toContain(
    '<pt idx="5"><v>2250</v></pt>'
  );
});

test('dropping an image file onto the grid inserts it without navigating', async ({
  page,
}) => {
  const beforeUrl = page.url();
  const cellBox = await page.locator('[data-address="D6"]').boundingBox();
  if (!cellBox) throw new Error('Cell D6 is not visible.');

  const prevented = await page.evaluate(
    async ({ clientX, clientY }) => {
      const canvas = document.createElement('canvas');
      canvas.width = 48;
      canvas.height = 32;
      const ctx = canvas.getContext('2d');
      if (ctx) {
        ctx.fillStyle = '#2563eb';
        ctx.fillRect(0, 0, 48, 32);
      }
      const pngBlob = await new Promise<Blob>((resolve, reject) =>
        canvas.toBlob(
          (b) => (b ? resolve(b) : reject(new Error('toBlob failed'))),
          'image/png'
        )
      );
      const dt = new DataTransfer();
      dt.items.add(
        new File([pngBlob], 'sheet-drop.png', { type: 'image/png' })
      );
      const surface = document.querySelector(
        '[data-testid="spreadsheet-drop-surface"]'
      );
      if (!surface) throw new Error('Spreadsheet drop surface missing');
      const enter = new DragEvent('dragenter', {
        bubbles: true,
        cancelable: true,
        clientX,
        clientY,
        dataTransfer: dt,
      });
      surface.dispatchEvent(enter);
      const drop = new DragEvent('drop', {
        bubbles: true,
        cancelable: true,
        clientX,
        clientY,
        dataTransfer: dt,
      });
      surface.dispatchEvent(drop);
      return {
        enterPrevented: enter.defaultPrevented,
        dropPrevented: drop.defaultPrevented,
      };
    },
    {
      clientX: cellBox.x + cellBox.width / 2,
      clientY: cellBox.y + cellBox.height / 2,
    }
  );

  expect(prevented.enterPrevented).toBe(true);
  expect(prevented.dropPrevented).toBe(true);
  expect(page.url()).toBe(beforeUrl);
  await expect(page.getByRole('figure', { name: 'sheet-drop' })).toHaveCount(1);
});

test('pasting a clipboard image and copying/pasting a selected image drawing works', async ({
  page,
}) => {
  await page.locator('[data-address="E5"]').click();

  await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = 48;
    canvas.height = 32;
    const ctx = canvas.getContext('2d');
    if (ctx) {
      ctx.fillStyle = '#16a34a';
      ctx.fillRect(0, 0, 48, 32);
    }
    const pngBlob = await new Promise<Blob>((resolve, reject) =>
      canvas.toBlob(
        (b) => (b ? resolve(b) : reject(new Error('toBlob failed'))),
        'image/png'
      )
    );
    const dt = new DataTransfer();
    dt.items.add(new File([pngBlob], 'pasted.png', { type: 'image/png' }));
    const grid = document.querySelector('[role="grid"]');
    if (!grid) throw new Error('Grid missing');
    grid.dispatchEvent(
      new ClipboardEvent('paste', {
        bubbles: true,
        cancelable: true,
        clipboardData: dt,
      })
    );
  });

  await expect(page.getByRole('figure', { name: 'pasted' })).toHaveCount(1);

  // Copy the newly selected picture and paste a duplicate.
  const copyHtml = await page.evaluate(() => {
    const dt = new DataTransfer();
    const active =
      document.activeElement ?? document.querySelector('[role="grid"]');
    if (!active) throw new Error('No active element');
    active.dispatchEvent(
      new ClipboardEvent('copy', {
        bubbles: true,
        cancelable: true,
        clipboardData: dt,
      })
    );
    return dt.getData('text/html');
  });
  expect(copyHtml).toContain('data-macro-sheet-image=');

  await page.evaluate((html) => {
    const dt = new DataTransfer();
    dt.setData('text/html', html);
    const grid = document.querySelector('[role="grid"]');
    if (!grid) throw new Error('Grid missing');
    grid.dispatchEvent(
      new ClipboardEvent('paste', {
        bubbles: true,
        cancelable: true,
        clipboardData: dt,
      })
    );
  }, copyHtml);

  await expect(page.getByRole('figure', { name: 'pasted' })).toHaveCount(2);
});
