import { expect, type Page, test } from '@playwright/test';

const NAMES = ['Gmail', 'Outlook', 'Slack', 'Claude Code, Codex, and ChatGPT'];

/**
 * A name narrower than this shows whole; a longer one keeps this much, the 6rem
 * it keeps before its badges wrap under it.
 */
const READABLE_NAME = 96;

type Layout = {
  table: number;
  headers: string[];
  names: { name: string; found: boolean; shown: number; full: number }[];
  overflowing: string[];
  /** Rows whose cells don't fill the grid's columns or sit under their headers. */
  misaligned: string[];
};

async function measure(page: Page): Promise<Layout> {
  const table = page.getByRole('table', { name: 'Integrations' });
  await expect(table.getByRole('row')).toHaveCount(NAMES.length + 1);
  await page.evaluate(() => document.fonts.ready);
  return table.evaluate((element, names) => {
    const rows = [...element.querySelectorAll('[role=rowgroup] > [role=row]')];
    const visible = (cell: Element) =>
      cell instanceof HTMLElement && cell.offsetParent !== null;
    const headers = [...element.querySelectorAll('[role=columnheader]')].filter(
      (header) => visible(header) && !header.classList.contains('sr-only')
    );
    const left = (cell: Element) =>
      Math.round(cell.getBoundingClientRect().left);
    return {
      table: element.getBoundingClientRect().width,
      headers: headers.map((header) => header.textContent?.trim() ?? ''),
      names: names.map((name) => {
        const label = [...element.querySelectorAll('span')].find(
          (span) => span.textContent === name && span.children.length === 0
        );
        return {
          name,
          found: label !== undefined,
          shown: label?.clientWidth ?? 0,
          full: label?.scrollWidth ?? 0,
        };
      }),
      misaligned: rows.flatMap((row) => {
        const cells = [...row.querySelectorAll(':scope > [role=cell]')].filter(
          visible
        );
        const columns = getComputedStyle(row)
          .gridTemplateColumns.split(' ')
          .filter(Boolean).length;
        const aligned =
          cells.length === columns &&
          headers.every((header, index) => left(header) === left(cells[index]));
        return aligned ? [] : [row.textContent ?? ''];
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
  for (const { name, found, shown, full } of layout.names) {
    const where = `${name} in a ${Math.round(layout.table)}px list`;
    expect(found && full > 0, where).toBe(true);
    expect(shown, where).toBeGreaterThanOrEqual(Math.min(full, READABLE_NAME));
  }
  expect(layout.overflowing).toEqual([]);
  expect(layout.misaligned).toEqual([]);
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

// The outage notice wraps inside the page at every width, phone included.
for (const width of [374, 700, 1200])
  test(`the outage notice wraps inside a ${width}px pane`, async ({ page }) => {
    await page.goto(`/?outage&width=${width}`);
    const notice = page.getByRole('status');
    await expect(notice).toHaveText(
      'We are currently experiencing an upstream issue with third party AI connections (MCPs). Learn more'
    );
    await expect(
      notice.getByRole('link', { name: 'Learn more' })
    ).toHaveAttribute('href', 'https://status.pipedream.com');
    const fits = await notice.evaluate((element) => {
      const box = element.getBoundingClientRect();
      const page = element.closest('[data-pane]')?.getBoundingClientRect();
      return (
        page !== undefined &&
        box.left >= page.left &&
        box.right <= page.right &&
        element.scrollWidth <= element.clientWidth
      );
    });
    expect(fits).toBe(true);
  });
