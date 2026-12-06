import { expect, test } from '@playwright/test';

// A short channel sits at the bottom of its pane. When the channel itself
// arrives after its messages, its "created" line appears above the first
// one, and the messages must stay where they are: under a pointer that is
// still, a frame with them pushed down moves hover to another message, and
// the toolbar the pointer was about to click goes with it.
const GROWTHS = [
  { name: 'still short', height: 80 },
  { name: 'now taller than its pane', height: 600 },
];

for (const growth of GROWTHS) {
  test(`a line arriving above a short channel, ${growth.name}, leaves the pointer on its message`, async ({
    page,
    isMobile,
  }) => {
    test.skip(isMobile, 'touch screens have no hover toolbar');
    await page.goto('/thread-list-growth.html');
    const good = page.locator('[data-message-id="good"]');
    await good.hover();
    const react = good.getByRole('button', { name: 'React ❤️' });
    await expect(react).toBeVisible();
    const box = await react.boundingBox();
    if (!box) throw new Error('The toolbar is not rendered');
    const before = await good.boundingBox();
    // Where a click on the toolbar puts the pointer: over the reply above.
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);

    await page.evaluate((height) => window.grow(height), growth.height);
    await expect(page.locator('[data-created-line]')).toBeAttached();
    // A few frames for hover to settle wherever it goes.
    await page.evaluate(
      () =>
        new Promise<void>((resolve) => {
          let frames = 5;
          const tick = () =>
            --frames > 0 ? requestAnimationFrame(tick) : resolve();
          requestAnimationFrame(tick);
        })
    );

    expect(await good.boundingBox()).toEqual(before);
    await expect(react).toBeVisible();
    await react.click({ timeout: 2_000 });
    expect(await page.evaluate(() => window.reacted)).toEqual(['good']);
  });
}
