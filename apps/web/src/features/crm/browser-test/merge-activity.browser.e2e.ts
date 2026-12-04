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

    test('a property change in Activity shows its new value, its name giving way first', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page.locator('[data-activity-action="property-changed"]');
      await expect(row).toContainText('2 changes', { timeout: 30_000 });
      const value = row.getByText('3', { exact: true });
      const shown = await value.evaluate((element) => {
        // The row clips what runs past it; the value must end inside every
        // box that clips it.
        let visibleRight = Number.POSITIVE_INFINITY;
        for (
          let box = element.parentElement;
          box && !box.hasAttribute('data-activity-row');
          box = box.parentElement
        ) {
          if (getComputedStyle(box).overflowX !== 'visible') {
            visibleRight = Math.min(
              visibleRight,
              box.getBoundingClientRect().right
            );
          }
        }
        const own = element.getBoundingClientRect();
        return {
          width: own.width,
          clipped: element.scrollWidth > element.clientWidth,
          inside: own.right <= visibleRight + 0.5,
        };
      });
      expect(shown.width, 'the new value keeps its width').toBeGreaterThan(0);
      expect(shown.clipped, 'the new value is not cut').toBe(false);
      expect(shown.inside, 'the new value is inside the row').toBe(true);
      const name = row.getByText('Expected Story Points', { exact: true });
      expect(
        await name.evaluate(
          (element) => element.scrollWidth > element.clientWidth
        ),
        'the property name gives way'
      ).toBe(true);
    });
  });
}
