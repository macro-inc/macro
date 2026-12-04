import { expect, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
});

// The phone's full-screen reply once centred its "To:" label on the whole
// wrapped list, so with recipients on two lines the label sat below the
// first one instead of beside it.
for (const width of [390, 320]) {
  test(`a reply's To label sits beside its first recipient line at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.goto(
      '/src/features/email-compose/browser-test/recipient-hotkeys.html?composer=reply&mobile&fullscreen'
    );
    await page.locator('[contenteditable="true"]').waitFor();
    // The fixture page has no viewport tag, so a phone device would lay it
    // out at 980px; the fixture's mobile and fullscreen flags give it the
    // phone's reply at this width instead.
    expect(await page.evaluate(() => innerWidth)).toBe(width);
    const label = page.getByText('To:', { exact: true });
    const row = label.locator('..');
    await row.getByRole('combobox').click();
    for (const address of [
      'a.rather.long.recipient.name@example.com',
      'another.recipient@example.com',
    ]) {
      await page.keyboard.type(address);
      await page.keyboard.press('Enter');
    }
    const chips = row.locator('[draggable="true"]');
    await expect(chips).toHaveCount(3);

    const middle = async (
      box: Promise<{ y: number; height: number } | null>
    ) => {
      const b = await box;
      return b ? b.y + b.height / 2 : Number.NaN;
    };
    const chipTops = await chips.evaluateAll((elements) =>
      elements.map((element) => Math.round(element.getBoundingClientRect().top))
    );
    // A long list still wraps onto more lines.
    expect(new Set(chipTops).size).toBeGreaterThan(1);
    const labelMiddle = await middle(label.boundingBox());
    const firstLineMiddle = await middle(chips.first().boundingBox());
    expect(Math.abs(labelMiddle - firstLineMiddle)).toBeLessThanOrEqual(4);
    // The Cc/Bcc caret stays on that line too.
    const caretMiddle = await middle(
      row.locator('button[aria-expanded]').boundingBox()
    );
    expect(Math.abs(caretMiddle - firstLineMiddle)).toBeLessThanOrEqual(4);
    await page.screenshot({
      path: test.info().outputPath(`reply-to-row-${width}.png`),
    });
  });
}
