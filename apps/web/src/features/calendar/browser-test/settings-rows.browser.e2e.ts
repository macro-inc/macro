import { expect, type Page, test } from '@playwright/test';
import { openFixture } from './serve-from-node';
import { answerSettings } from './settings-routes';

/**
 * Where each row of the page's cards starts: its first word, icon or
 * checkbox. A card's rows are its children, and the rows of an account's
 * group of calendars.
 */
function rowStarts(page: Page) {
  return page.locator('main').evaluate((main) => {
    const start = (row: Element) => {
      let left = Number.POSITIVE_INFINITY;
      const walker = document.createTreeWalker(
        row,
        NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT
      );
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        let box: DOMRect | undefined;
        if (node instanceof Text && node.textContent?.trim()) {
          const range = document.createRange();
          range.selectNodeContents(node);
          box = range.getBoundingClientRect();
        } else if (node instanceof SVGSVGElement) {
          box = node.getBoundingClientRect();
        } else if (
          node instanceof HTMLInputElement &&
          node.type === 'checkbox'
        ) {
          // The box people see follows the visually hidden input.
          box = node.nextElementSibling?.getBoundingClientRect();
        }
        if (box?.width) left = Math.min(left, box.left);
      }
      return Math.round(left);
    };
    const cards = [...main.querySelectorAll('section[aria-label] > section')];
    return cards
      .flatMap((card) =>
        [...card.children].flatMap((child) =>
          child.matches('[role="group"]') ? [...child.children] : [child]
        )
      )
      .map((row) => ({
        row: row.textContent?.trim().slice(0, 40) ?? '',
        start: start(row),
      }));
  });
}

/** The edge most rows start on, so a failure names the rows off it. */
function commonStart(rows: { start: number }[]) {
  const counts = new Map<number, number>();
  for (const { start } of rows) counts.set(start, (counts.get(start) ?? 0) + 1);
  return [...counts].sort(([, a], [, b]) => b - a)[0][0];
}

async function screenshot(page: Page, name: string) {
  if (process.env.SETTINGS_SCREENSHOT_DIR)
    await page.screenshot({
      path: `${process.env.SETTINGS_SCREENSHOT_DIR}/${name}.png`,
      fullPage: true,
    });
}

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
  isMobile: true,
});

// Class web-cal-settings-row-edge: when this fails, a row of the phone
// Calendar settings page or its Busy calendars page starts at another left
// edge than the rest: a choice, a row that is one button, or a calendar.
// iOS Dynamic Type sets the root font size, so the edge holds at a larger one
// too: a fixed pixel inset beside a rem one splits it there.
for (const rootFontSize of [16, 24]) {
  test(`every row starts on one edge, Busy calendars too, at a ${rootFontSize}px root font`, async ({
    page,
  }) => {
    await answerSettings(page);
    await openFixture(page, '/settings.html?surface=phone');
    await page.addStyleTag({
      content: `html { font-size: ${rootFontSize}px; }`,
    });
    const main = page.locator('main');
    await expect(
      main.getByRole('button', { name: 'Share with teammates', exact: true })
    ).toHaveAccessibleDescription('Busy blocks');
    await expect(main.getByText('work@example.com')).toBeVisible();
    await expect(main.getByText('New York')).toBeVisible();
    await expect(
      main.getByRole('button', { name: /^Busy calendars/ })
    ).toContainText('2');

    const rows = await rowStarts(page);
    expect(rows.length).toBeGreaterThan(10);
    const edge = commonStart(rows);
    expect(rows.filter((row) => row.start !== edge)).toEqual([]);
    await screenshot(page, 'settings-rows-phone');

    await main.getByRole('button', { name: /^Busy calendars/ }).click();
    await expect(main.getByRole('checkbox', { name: /^Work/ })).toBeChecked();
    const busy = await rowStarts(page);
    expect(busy.length).toBeGreaterThan(3);
    expect(busy.filter((row) => row.start !== edge)).toEqual([]);
    await screenshot(page, 'settings-rows-phone-busy');
  });
}
