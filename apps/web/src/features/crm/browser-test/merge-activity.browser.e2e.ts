import { expect, test } from '@playwright/test';

// A cold Vite server compiles the app's shared modules for the first page.
test.setTimeout(120_000);

const DEVICES = [
  { name: 'desktop', width: 1280, height: 800, hasTouch: false },
  { name: 'phone', width: 390, height: 844, hasTouch: true },
] as const;

for (const device of DEVICES) {
  test.describe(device.name, () => {
    test.use({
      viewport: { width: device.width, height: device.height },
      hasTouch: device.hasTouch,
    });

    test('a merge in Activity shows the whole address that tells namesakes apart', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page.locator('[data-activity-action="record-merged"]');
      await expect(row).toContainText(
        'merged Robin Okafor (r.okafor.namesake@mail.example.com) into this',
        { timeout: 30_000 }
      );
      const phrase = row.getByText(/merged Robin Okafor/);
      const clipped = await phrase.evaluate(
        (element) =>
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight
      );
      expect(clipped, 'the line wraps instead of cutting the address').toBe(
        false
      );
      const panel = await page
        .getByRole('region', { name: 'Activity' })
        .boundingBox();
      const box = await phrase.boundingBox();
      expect(box!.x + box!.width).toBeLessThanOrEqual(panel!.x + panel!.width);
      await expect(row.locator('time')).toBeVisible();
      const dropped = page.locator('[data-activity-merge-dropped] li');
      await expect(dropped).toContainText(
        'dropped from Robin Okafor (r.okafor.namesake@mail.example.com)'
      );
      const droppedClipped = await dropped.evaluate(
        (element) =>
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight
      );
      expect(
        droppedClipped,
        'the dropped value wraps instead of cutting the address'
      ).toBe(false);
      await page.screenshot({
        path: test.info().outputPath('merge-activity.png'),
      });
    });
  });
}
