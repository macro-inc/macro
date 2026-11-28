import { expect, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.CHART_SCREENSHOT_DIR;

for (const theme of ['light', 'dark'] as const) {
  test(`a view's charts draw inside the conversation width (${theme})`, async ({
    page,
    isMobile,
  }, testInfo) => {
    // A cold dev server loads the renderer's whole module graph first.
    test.setTimeout(90_000);
    await page.goto(`/?charts&theme=${theme}`);
    const charts = page.getByRole('img', { name: /chart\.$/ });
    await expect(charts).toHaveCount(3, { timeout: 60_000 });
    await expect(
      page.getByRole('img', { name: 'Trial starts per day. Bar chart.' })
    ).toBeVisible();
    for (const [name, mark] of [
      ['Trial starts per day. Bar chart.', 'bar'],
      ['Trials and conversions. Line chart.', 'line'],
      ['Signups by plan. Bar chart.', 'bar'],
    ] as const) {
      const chart = page.getByRole('img', { name });
      await expect(chart.locator(`svg g[aria-label="${mark}"]`)).toHaveCount(1);
    }

    // A view titled like its one chart prints the title once.
    await expect(page.getByText('Trials and conversions')).toHaveCount(1);
    // Several series get a legend; one series does not.
    await expect(page.locator('.macro-chart-swatch')).toHaveText([
      'Trials',
      'Paid',
      'This week',
      'Last week',
    ]);

    const viewport = await page.evaluate(() => ({
      width: document.documentElement.clientWidth,
      scroll: document.documentElement.scrollWidth,
    }));
    if (isMobile) expect(viewport.width).toBe(390);
    expect(viewport.scroll).toBeLessThanOrEqual(viewport.width);
    for (const figure of await page.locator('figure').all()) {
      const box = await figure.evaluate((element) => {
        const rect = element.getBoundingClientRect();
        const svg = element.querySelector('svg')?.getBoundingClientRect();
        return { right: rect.right, svgRight: svg?.right ?? 0 };
      });
      expect(box.right).toBeLessThanOrEqual(viewport.width);
      expect(box.svgRight).toBeLessThanOrEqual(box.right);
    }

    expect(
      await page.evaluate(() => document.documentElement.dataset.themeLight)
    ).toBe(String(theme === 'light'));
    if (SCREENSHOT_DIR) {
      // The app's stylesheet keeps the page to the viewport, so the fixture
      // scrolls inside it; take each view on its own.
      const views = await page.locator('#charts > *').all();
      for (const [index, view] of views.entries()) {
        await view.screenshot({
          path: `${SCREENSHOT_DIR}/chart-${index + 1}-${testInfo.project.name}-${theme}.png`,
        });
      }
    }
  });
}
