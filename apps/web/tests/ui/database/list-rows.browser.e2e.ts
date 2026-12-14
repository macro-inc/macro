import { type Browser, expect, type Locator, test } from '@playwright/test';

const SHORT_NAME = 'Ox Logistics';
const LONG_NAME =
  'Northwind Regional Logistics and Freight Holdings International';
const LONG_WEBSITE =
  'a-rather-long-website-for-the-people-and-companies-list-row-layout-check.example';
const LISTS = {
  People: {
    short: {
      name: SHORT_NAME,
      detail: `a-rather-long-mailbox-for-the-people-row-check@${LONG_WEBSITE}`,
    },
    long: { name: LONG_NAME, detail: 'ops@northwind.example' },
  },
  Companies: {
    short: { name: SHORT_NAME, detail: LONG_WEBSITE },
    long: { name: LONG_NAME, detail: 'northwind.example' },
  },
} as const;

async function openFixture(browser: Browser, width: number) {
  const context = await browser.newContext({
    viewport: { width, height: 800 },
  });
  const page = await context.newPage();
  // This fixture renders only the production rows and styles, never a backend.
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await page.route(
    (url) =>
      url.origin !== origin ||
      /^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname),
    (route) => route.fulfill({ status: 404, body: '' })
  );
  await page.goto('/tests/ui/database/list-rows.html');
  await expect(
    page.getByRole('region', { name: 'Companies', exact: true })
  ).toBeVisible({ timeout: 60_000 });
  await page.evaluate(() => document.fonts.ready);
  return { context, page };
}

type Part = { right: number; width: number; cut: boolean; ellipsis: boolean };

/**
 * Measures the row's truncating name and detail, found by their whole text,
 * and the right edge of the name's column.
 */
function measureRow(
  list: Locator,
  texts: { name: string; detail: string }
): Promise<{ name: Part; detail: Part; columnRight: number }> {
  return list.evaluate((element, wanted) => {
    const truncating = (text: string) => {
      let box = [...element.querySelectorAll('*')].findLast(
        (child) => child.textContent === text
      )!;
      // The title's own text sits in an inline span, which never clips.
      const clips = (style: CSSStyleDeclaration) =>
        style.textOverflow === 'ellipsis' && style.display !== 'inline';
      while (!clips(getComputedStyle(box))) box = box.parentElement!;
      return box;
    };
    const part = (box: Element) => {
      const rect = box.getBoundingClientRect();
      return {
        right: rect.right,
        width: rect.width,
        cut: box.scrollWidth > box.clientWidth,
        ellipsis: getComputedStyle(box).textOverflow === 'ellipsis',
      };
    };
    const name = truncating(wanted.name);
    return {
      name: part(name),
      detail: part(truncating(wanted.detail)),
      columnRight: name.parentElement!.getBoundingClientRect().right,
    };
  }, texts);
}

// The app's People and Companies lists at a wide window and a narrower one.
for (const width of [1599, 1024]) {
  for (const [label, rows] of Object.entries(LISTS)) {
    test(`${label} keeps a short name whole beside a long detail at ${width} px`, async ({
      browser,
    }) => {
      const { context, page } = await openFixture(browser, width);
      try {
        const list = page.getByRole('region', { name: label, exact: true });
        const short = await measureRow(list, rows.short);
        const long = await measureRow(list, rows.long);

        for (const row of [short, long]) {
          // A name is cut only once its detail has no room left.
          if (row.name.cut) expect(row.detail.width).toBeLessThan(1);
          else expect(row.detail.width).toBeGreaterThan(0);
          // A detail is cut only once it fills the room up to the column's edge.
          if (row.detail.cut) {
            expect(row.detail.right).toBeCloseTo(row.columnRight, 0);
          }
        }
        expect(short.name.cut).toBe(false);
        if (width === 1599 && label === 'Companies') {
          expect(short.detail.cut).toBe(false);
        }
        // The short name's long detail is cut wherever it can't fit, and only
        // People's 167 px at 1,024 px, beside its role and company columns,
        // is too narrow for the long name.
        if (width === 1024 || label === 'People') {
          expect(short.detail).toMatchObject({ cut: true, ellipsis: true });
        }
        if (width === 1024 && label === 'People') {
          expect(long.name).toMatchObject({ cut: true, ellipsis: true });
        }
      } finally {
        await context.close();
      }
    });
  }
}
