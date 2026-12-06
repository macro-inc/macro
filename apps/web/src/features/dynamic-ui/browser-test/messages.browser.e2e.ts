import { expect, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.MESSAGE_ROWS_SCREENSHOT_DIR;

for (const width of [1100, 390, 320]) {
  test(`listed channel messages show who wrote them and their words in ${width}px`, async ({
    page,
    isMobile,
  }, testInfo) => {
    // A cold dev server loads the Markdown renderer's module graph first.
    test.setTimeout(90_000);
    await page.goto('/?messages');
    await page.locator('#results').evaluate((element, value) => {
      element.style.maxWidth = `${value}px`;
    }, width);
    const long = page.getByRole('button', {
      name: 'Open message from Ada Lovelace in Acme support',
    });
    await expect(long).toHaveCount(2, { timeout: 60_000 });
    await expect(long.first()).toContainText('routine');
    // Its channel and when, in the app's relative date words.
    await expect(long.first()).toContainText(/Acme support · \S/);
    // A message the channel loaded without its words still opens.
    await expect(
      page.getByRole('button', { name: 'Open Acme support', exact: true })
    ).toBeVisible();
    // A message of only attachments says so.
    await expect(
      page.getByRole('button', {
        name: 'Open message from Ada Lovelace in Globex support',
      })
    ).toContainText('Sent an attachment');

    // Every row stays inside its card: long words, links and names truncate.
    for (const card of await page.getByRole('region').all()) {
      expect(
        await card.evaluate(
          (element) => element.scrollWidth <= element.clientWidth
        )
      ).toBe(true);
    }
    for (const row of await page.getByRole('button').all()) {
      const box = await row.evaluate((element) => ({
        width: element.clientWidth,
        scrollWidth: element.scrollWidth,
        height: element.clientHeight,
      }));
      expect(box.scrollWidth).toBeLessThanOrEqual(box.width);
      if (isMobile) expect(box.height).toBeGreaterThanOrEqual(44);
    }

    // A message the viewer can't read, one that is gone, and one still
    // loading are no buttons and show none of it; the gone one is struck.
    await expect(page.getByText("You don't have access")).toHaveCount(1);
    await expect(page.getByText('Channel message · Deleted')).toHaveCount(1);
    await expect(page.getByText('Gone')).toHaveCount(0);
    await expect(
      page.getByRole('button', { name: 'Open Message', exact: true })
    ).toHaveCount(0);
    const struck = page
      .locator('[data-card-row]')
      .filter({ hasText: 'Channel message · Deleted' })
      .getByText('Message', { exact: true });
    await expect(struck).toHaveCSS('text-decoration-line', 'line-through');

    // Pressing a row's words (inert Markdown) opens it; a reply opens in its
    // thread.
    const words = await long.first().locator('.markdown-content').boundingBox();
    if (!words) throw new Error('The row shows no words');
    const point = { x: words.x + 20, y: words.y + words.height / 2 };
    if (isMobile) await page.touchscreen.tap(point.x, point.y);
    else await page.mouse.click(point.x, point.y);
    await expect(page.getByLabel('Opened message')).toHaveText('message-1');
    if (isMobile) await long.nth(1).tap();
    else await long.nth(1).click();
    await expect(page.getByLabel('Opened message')).toHaveText(
      'message-2 in message-1'
    );

    if (SCREENSHOT_DIR) {
      await page.screenshot({
        path: `${SCREENSHOT_DIR}/messages-${testInfo.project.name}-${width}.png`,
        fullPage: true,
      });
    }
  });
}
