import { type Browser, expect, type Locator, test } from '@playwright/test';

const LONG = {
  name: 'Northwind Regional Logistics and Freight Holdings',
  detail: 'northwind-regional-logistics.example',
};
const SHORT = {
  name: 'Ox',
  detail: 'a-rather-long-domain-name-for-the-add-deal-layout-check.example',
};

async function openFixture(browser: Browser, phone: boolean) {
  const context = await browser.newContext({
    viewport: { width: phone ? 390 : 1280, height: 800 },
    isMobile: phone,
    hasTouch: phone,
  });
  const page = await context.newPage();
  // This fixture renders only the production search and styles, never a backend.
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await page.route(
    (url) =>
      url.origin !== origin ||
      /^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname),
    (route) => route.fulfill({ status: 404, body: '' })
  );
  await page.goto('/tests/ui/database/record-search.html');
  await expect(
    page.getByRole('region', { name: 'Short company', exact: true })
  ).toBeVisible({ timeout: 60_000 });
  await page.evaluate(() => document.fonts.ready);
  const press = (target: Locator) => (phone ? target.tap() : target.click());
  return { context, page, press };
}

type Part = { right: number; width: number; cut: boolean; ellipsis: boolean };

/** Measures a row's name and detail, found by their whole text. */
function measureTexts(
  row: Locator,
  texts: { name: string; detail: string }
): Promise<{ name: Part; detail: Part }> {
  return row.evaluate((element, wanted) => {
    const part = (box: Element) => {
      const rect = box.getBoundingClientRect();
      return {
        right: rect.right,
        width: rect.width,
        cut: box.scrollWidth > box.clientWidth,
        ellipsis: getComputedStyle(box).textOverflow === 'ellipsis',
      };
    };
    const byText = (text: string) =>
      [...element.querySelectorAll('*')].findLast(
        (child) => child.textContent === text
      )!;
    return {
      name: part(byText(wanted.name)),
      detail: part(byText(wanted.detail)),
    };
  }, texts);
}

for (const phone of [true, false]) {
  const device = phone ? 'a phone' : 'desktop';

  test(`Add deal's chosen company keeps a short name whole on ${device}`, async ({
    browser,
  }) => {
    const { context, page } = await openFixture(browser, phone);
    try {
      for (const [label, texts] of [
        ['Long company', LONG],
        ['Short company', SHORT],
      ] as const) {
        const region = page.getByRole('region', { name: label, exact: true });
        const geometry = await measureTexts(region, texts);
        const change = await region
          .getByRole('button', { name: 'Change company' })
          .boundingBox();
        expect(geometry.detail.right).toBeLessThanOrEqual(change!.x + 1);
        // The detail takes only the room the name leaves: the name is cut
        // only once the detail is gone.
        if (geometry.name.cut) expect(geometry.detail.width).toBeLessThan(1);
        if (texts === SHORT) expect(geometry.name.cut).toBe(false);
        if (!phone) continue;
        if (texts === LONG)
          expect(geometry.name.cut && geometry.name.ellipsis).toBe(true);
        else expect(geometry.detail.cut && geometry.detail.ellipsis).toBe(true);
      }
    } finally {
      await context.close();
    }
  });

  test(`Add deal's company list stays on screen and keeps a short name whole on ${device}`, async ({
    browser,
  }) => {
    const { context, page, press } = await openFixture(browser, phone);
    try {
      const search = page.getByRole('combobox', {
        name: 'Find or add a company',
      });
      await press(search);
      await page.keyboard.type('o');
      const listbox = page.getByRole('listbox');
      await expect(listbox).toBeVisible();
      const measureList = () =>
        listbox.evaluate((element) => {
          const list = element
            .closest('.menu-surface')!
            .getBoundingClientRect();
          const field = document
            .querySelector('input[aria-label="Find or add a company"]')!
            .parentElement!.getBoundingClientRect();
          const positioner = element.closest<HTMLElement>(
            '[data-popper-positioner]'
          )!;
          return {
            placed:
              positioner.style.getPropertyValue('--kb-popper-anchor-width') !==
              '',
            left: list.left,
            right: list.right,
            width: list.width,
            field: field.width,
            screen: window.innerWidth,
          };
        });
      // Placed once Kobalte has measured the field, a frame after it opens.
      await expect.poll(async () => (await measureList()).placed).toBe(true);
      const list = await measureList();
      expect(list.left).toBeGreaterThanOrEqual(0);
      expect(list.right).toBeLessThanOrEqual(list.screen);
      expect(list.width).toBeGreaterThanOrEqual(list.field - 1);

      const shortRow = await measureTexts(
        listbox.getByRole('option', { name: SHORT.name, exact: true }),
        SHORT
      );
      expect(shortRow.name.cut).toBe(false);
      const longRow = await measureTexts(
        listbox.getByRole('option', { name: LONG.name, exact: true }),
        LONG
      );
      if (longRow.name.cut) expect(longRow.detail.width).toBeLessThan(1);
      if (phone) {
        expect(shortRow.detail.cut && shortRow.detail.ellipsis).toBe(true);
        expect(longRow.name.cut).toBe(true);
      } else {
        // Desktop's list grows past its field to fit its rows, as before.
        expect(shortRow.detail.cut).toBe(false);
        expect(longRow.name.cut).toBe(false);
      }
    } finally {
      await context.close();
    }
  });
}
