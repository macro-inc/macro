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
    // wide, each in its own place.
    const crowded = page.getByRole('img', {
      name: 'Trial starts by source. Bar chart.',
    });
    // Plot's own SVG; the legend's swatches are SVGs too.
    const plot = crowded.locator('svg:has(g[aria-label])');
    await expect(plot).toHaveCount(1);
    const drawnBars = () =>
      plot.evaluate((svg) =>
        Array.from(svg.querySelectorAll('g[aria-label="bar"] rect'), (bar) =>
          bar.getBoundingClientRect()
        ).filter((box) => box.height > 0)
      );
    const drawn = await drawnBars();
    expect(drawn).toHaveLength(150);
    expect(Math.min(...drawn.map((box) => box.width))).toBeGreaterThan(0.999);
    expect(
      new Set(drawn.map((box) => (box.left + box.width / 2).toFixed(2))).size
    ).toBe(150);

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

    // At phone width the month crowds into bars a pixel or so wide, on a
    // 1x desktop display as on a 3x phone. The tip lists the day under the
    // pointer with every series' value: low on a tall bar (Oct 31's Email,
    // 7) or a short one (Direct, 1). Bars come day by day, each day's in
    // series order.
    if (!isMobile) await page.setViewportSize({ width: 390, height: 844 });
    await crowded.scrollIntoViewIfNeeded();
    // Plot redraws the chart for its new width.
    await expect
      .poll(async () => (await drawnBars()).at(0)?.width)
      .toBeLessThan(1.5);
    const narrow = await drawnBars();
    expect(narrow).toHaveLength(150);
    const tip = crowded.locator('g[aria-label="tip"]');
    for (const [index, value] of [
      [5 + 3, 'Email: 7'],
      [5 + 4, 'Direct: 1'],
    ] as const) {
      const bar = narrow[index];
      await page.mouse.move(bar.left + bar.width / 2, bar.bottom - 3);
      await expect(tip).toContainText('Oct 31');
      await expect(tip).toContainText(value);
    }
    // A day's outermost edges, its first bar's left and its last bar's
    // right, answer for that day and not the next.
    for (let day = 0; day < 30; day++) {
      const middle = narrow[day * 5 + 2];
      await page.mouse.move(middle.left + middle.width / 2, middle.bottom - 1);
      await expect(tip).toBeVisible();
      const answer = await tip.textContent();
      expect(answer).toContain(`Search: ${1 + ((day * 3) % 7)}`);
      const first = narrow[day * 5];
      const last = narrow[day * 5 + 4];
      for (const x of [first.left + 0.1, last.right - 0.1]) {
        await page.mouse.move(x, middle.bottom - 1);
        await expect(tip).toHaveText(answer ?? '');
      }
    }
  });
}
