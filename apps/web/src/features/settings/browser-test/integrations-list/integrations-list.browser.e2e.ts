import { expect, type Page, test } from '@playwright/test';

const NAMES = ['Gmail', 'Outlook', 'Slack', 'Claude Code, Codex, and ChatGPT'];

/** A name narrower than this shows whole; a longer one keeps this much. */
const READABLE_NAME = 120;

type Layout = {
  table: number;
  headers: string[];
  names: { name: string; shown: number; full: number }[];
  overflowing: string[];
};

async function measure(page: Page): Promise<Layout> {
  const table = page.getByRole('table', { name: 'Integrations' });
  await expect(table.getByRole('row')).toHaveCount(NAMES.length + 1);
  return table.evaluate((element, names) => {
    const rows = [...element.querySelectorAll('[role=rowgroup] > [role=row]')];
    return {
      table: element.getBoundingClientRect().width,
      headers: [...element.querySelectorAll('[role=columnheader]')]
        .filter(
          (header) =>
            header instanceof HTMLElement &&
            header.offsetParent !== null &&
            !header.classList.contains('sr-only')
        )
        .map((header) => header.textContent?.trim() ?? ''),
      names: names.map((name) => {
        const label = [...element.querySelectorAll('span')].find(
          (span) => span.textContent === name && span.children.length === 0
        );
        return {
          name,
          shown: label?.clientWidth ?? 0,
          full: label?.scrollWidth ?? 0,
        };
      }),
      overflowing: rows.flatMap((row) => {
        const edge = row.getBoundingClientRect().right;
        const cells = [...row.querySelectorAll(':scope > [role=cell]')];
        return cells.some(
          (cell) => cell.getBoundingClientRect().right > edge + 1
        )
          ? [row.textContent ?? '']
          : [];
      }),
    };
  }, NAMES);
}

function expectReadable(layout: Layout) {
  for (const { name, shown, full } of layout.names)
    expect(
      shown,
      `${name} in a ${Math.round(layout.table)}px list`
    ).toBeGreaterThanOrEqual(Math.min(full, READABLE_NAME));
  expect(layout.overflowing).toEqual([]);
}

test.describe('desktop', () => {
  test.skip(({ isMobile }) => isMobile, 'pane widths are a desktop split');

  // Settings' own sidebar takes about 225px of a split; 700 is the width a
  // half-screen split on a 1920px window leaves the page.
  for (const width of [440, 560, 700, 800, 900, 1000, 1200])
    test(`names stay readable in a ${width}px pane`, async ({ page }) => {
      await page.goto(`/?width=${width}`);
      const layout = await measure(page);
      expectReadable(layout);

      const expected = ['Name'];
      if (layout.table >= 860) expected.push('Category');
      if (layout.table >= 640) expected.push('Status');
      expect(layout.headers).toEqual(expected);
    });
});

test('names stay readable on a phone', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'phone layout');
  // A 390px phone's Settings sheet leaves the list 334px, as this width does.
  await page.goto('/?width=374');
  const layout = await measure(page);
  expectReadable(layout);
  expect(layout.headers).toEqual(['Name']);
  await expect(
    page.getByRole('row', { name: /Gmail/ }).getByLabel('3 accounts')
  ).toBeVisible();
});
