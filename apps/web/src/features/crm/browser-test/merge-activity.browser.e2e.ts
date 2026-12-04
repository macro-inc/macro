import { expect, test } from '@playwright/test';

// A cold Vite server compiles the app's shared modules for the first page.
test.setTimeout(120_000);

// How much of an element shows: the row clips what runs past it, so only the
// part left of every box that clips it is seen.
function shownOf(element: Element) {
  let visibleRight = Number.POSITIVE_INFINITY;
  for (
    let box = element.parentElement;
    box && !box.hasAttribute('data-activity-row');
    box = box.parentElement
  ) {
    if (getComputedStyle(box).overflowX !== 'visible') {
      visibleRight = Math.min(visibleRight, box.getBoundingClientRect().right);
    }
  }
  const own = element.getBoundingClientRect();
  return {
    width: own.width,
    visible: Math.max(0, Math.min(own.right, visibleRight) - own.left),
    clipped: element.scrollWidth > element.clientWidth,
    inside: own.right <= visibleRight + 0.5,
  };
}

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
      const row = page
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Expected Story Points' });
      await expect(row).toContainText('2 changes', { timeout: 30_000 });
      const value = row.getByText('3', { exact: true });
      const shown = await value.evaluate(shownOf);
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

    test('a change to several long options in Activity shows the first and how many more', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      await expect(row).toContainText('4 changes', { timeout: 30_000 });
      const first = row.getByText('North America enterprise accounts', {
        exact: true,
      });
      await expect(first).toBeVisible({ timeout: 30_000 });
      const firstShown = await first.evaluate(shownOf);
      expect(
        firstShown.visible,
        'the first option shows its first letters'
      ).toBeGreaterThanOrEqual(20);
      const more = row.getByText('+3', { exact: true });
      await expect(more).toBeVisible();
      const moreShown = await more.evaluate(shownOf);
      expect(moreShown.clipped, 'the count is not cut').toBe(false);
      expect(moreShown.inside, 'the count is inside the row').toBe(true);
      const rest = await row
        .getByText(
          'Europe and Middle East mid-market, Asia Pacific channel partners, Latin America direct sales'
        )
        .boundingBox();
      expect(
        rest!.width,
        'the other options are named for screen readers only'
      ).toBeLessThanOrEqual(1);
      await page.screenshot({
        path: test.info().outputPath('several-options.png'),
      });
    });

    test('adding one option to several in Activity names the one added', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Tags' });
      const added = row.getByText('Urgent', { exact: true });
      await expect(added).toBeVisible({ timeout: 30_000 });
      const shown = await added.evaluate(shownOf);
      expect(shown.visible, 'the added option shows').toBeGreaterThanOrEqual(
        20
      );
      await expect(row.getByText('+1', { exact: true })).toBeVisible();
      const before = await row.getByText('Bug', { exact: true }).all();
      expect(
        before,
        'the option already there shows once, before'
      ).toHaveLength(1);
    });
  });
}
