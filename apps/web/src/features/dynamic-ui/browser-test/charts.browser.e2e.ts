import { expect, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.CHART_SCREENSHOT_DIR;
// The series of the fixture's crowded chart (`charts.tsx`).
const SOURCES = ['Search', 'Social', 'Referral', 'Email', 'Direct'];

for (const theme of ['light', 'dark'] as const) {
  test(`a view's charts draw inside the conversation width (${theme})`, async ({
    page,
    isMobile,
  }, testInfo) => {
    // A cold dev server loads the renderer's whole module graph first.
    test.setTimeout(90_000);
    await page.goto(`/?charts&theme=${theme}`);
    const charts = page.getByRole('img', { name: /chart\.$/ });
    await expect(charts).toHaveCount(4, { timeout: 60_000 });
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
      ...SOURCES,
    ]);

    // A month of five sources draws all 150 values, as bars at least a pixel
    // wide or, where columns are too crowded for bars, as one-pixel rules.
    const crowded = page.getByRole('img', {
      name: 'Trial starts by source. Bar chart.',
    });
    // Plot's own SVG; the legend's swatches are SVGs too.
    const plot = crowded.locator('svg:has(g[aria-label])');
    await expect(plot).toHaveCount(1);
    const drawn = await plot.evaluate((svg) => {
      const bars = Array.from(
        svg.querySelectorAll('g[aria-label="bar"] rect'),
        (bar) => bar.getBoundingClientRect().width
      );
      const rules = Array.from(
        svg.querySelectorAll('g[aria-label="rule"] line'),
        (line) => line.getBoundingClientRect()
      ).filter((rule) => rule.height > 0);
      return {
        bars: bars.length,
        thinnest: Math.min(...bars),
        rules: rules.length,
        places: new Set(rules.map((rule) => rule.left.toFixed(1))).size,
      };
    });
    if (drawn.bars > 0) {
      expect(drawn.bars).toBe(150);
      expect(drawn.thinnest).toBeGreaterThanOrEqual(1);
    } else {
      expect(drawn.rules).toBe(150);
      expect(drawn.places).toBe(150);
    }
    if (isMobile) {
      expect(drawn.rules).toBe(150);
      // The tip lists the day under the pointer, with every series' value,
      // low on a tall rule (Oct 31's Email, 7) or a short one (Direct, 1).
      // Rules come day by day, each day's in series order.
      await crowded.scrollIntoViewIfNeeded();
      const tip = crowded.locator('g[aria-label="tip"]');
      for (const [index, value] of [
        [5 + 3, 'Email: 7'],
        [5 + 4, 'Direct: 1'],
      ] as const) {
        const point = await plot.evaluate((svg, index) => {
          const rule = Array.from(
            svg.querySelectorAll('g[aria-label="rule"] line'),
            (line) => line.getBoundingClientRect()
          ).filter((box) => box.height > 0)[index];
          return { x: rule.left + rule.width / 2, y: rule.bottom - 3 };
        }, index);
        await page.mouse.move(point.x, point.y);
        await expect(tip).toContainText('Oct 31');
        await expect(tip).toContainText(value);
      }
    }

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
