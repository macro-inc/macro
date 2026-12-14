import { expect, test } from '@playwright/test';

const NAME = 'Northwind Regional Logistics and Freight Holdings';
const DOMAIN = 'northwind-regional-logistics.example';

for (const phone of [true, false]) {
  test(`a chosen company's name and domain fit their row on ${phone ? 'a phone' : 'desktop'}`, async ({
    browser,
  }) => {
    const context = await browser.newContext({
      viewport: { width: phone ? 390 : 1280, height: 800 },
      isMobile: phone,
      hasTouch: phone,
    });
    const page = await context.newPage();
    try {
      // This fixture renders only the production picker and styles, never a backend.
      await page.route('**/*', (route) => {
        const url = new URL(route.request().url());
        return url.origin ===
          new URL(test.info().project.use.baseURL!).origin &&
          !/^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname)
          ? route.continue()
          : route.fulfill({ status: 404, body: '' });
      });
      await page.goto('/tests/ui/database/company-select.html');
      const trigger = page.getByRole('button', { name: `Company: ${NAME}` });
      await expect(trigger).toBeVisible({ timeout: 60_000 });
      await page.evaluate(() => document.fonts.ready);
      const row = await page
        .getByRole('region', { name: 'Company' })
        .boundingBox();
      const geometry = await trigger.evaluate(
        (button, texts) => {
          const span = (text: string) =>
            [...button.querySelectorAll('span')].find(
              (element) => element.textContent === text
            )!;
          const measure = (element: Element) => {
            const box = element.getBoundingClientRect();
            return {
              left: box.left,
              right: box.right,
              width: box.width,
              cut: element.scrollWidth > element.clientWidth,
              ellipsis: getComputedStyle(element).textOverflow === 'ellipsis',
            };
          };
          const icons = button.querySelectorAll('svg');
          return {
            trigger: measure(button),
            name: measure(span(texts.name)),
            domain: measure(span(texts.domain)),
            caret: measure(icons[icons.length - 1]),
          };
        },
        { name: NAME, domain: DOMAIN }
      );
      expect(row).not.toBeNull();
      expect(geometry.trigger.right).toBeLessThanOrEqual(
        row!.x + row!.width + 1
      );
      expect(geometry.caret.right).toBeLessThanOrEqual(
        geometry.trigger.right + 1
      );
      expect(geometry.caret.left).toBeGreaterThanOrEqual(
        geometry.domain.right - 1
      );
      if (phone) {
        expect(geometry.name.cut && geometry.name.ellipsis).toBe(true);
        expect(geometry.domain.cut && geometry.domain.ellipsis).toBe(true);
        // As in the list's rows, the domain shrinks faster than the name.
        expect(geometry.name.width).toBeGreaterThan(geometry.domain.width);
      } else {
        expect(geometry.name.cut).toBe(false);
        expect(geometry.domain.cut).toBe(false);
      }
    } finally {
      await context.close();
    }
  });
}
