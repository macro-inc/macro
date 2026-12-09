import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/settings-narrow-layout/index.html';

async function openFixture(
  page: Page,
  shown: 'general' | 'sounds',
  width?: number
) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(`${fixture}?page=${shown}${width ? `&width=${width}` : ''}`);
}

/**
 * Where each settings row's label and control sit, and what spills past the
 * row: rows whose control overlaps the label, a title broken over lines or a
 * description squeezed narrower than it can be read, and anything drawn past
 * the row's padding.
 */
async function settingsRowLayout(page: Page) {
  await page.evaluate(() => document.fonts.ready);
  return page.evaluate(() => {
    const rows = [
      ...document.querySelectorAll<HTMLElement>(
        'div[data-settings-target][tabindex="-1"]'
      ),
    ];
    // The settings page scrolls inside its own element, so anything too wide
    // for the pane (a header, a section title) scrolls there, not the window.
    const settingsPage = document.querySelector('[data-settings-page]');
    return {
      pageScrolls:
        !settingsPage ||
        settingsPage.scrollWidth > settingsPage.clientWidth ||
        document.documentElement.scrollWidth >
          document.documentElement.clientWidth,
      rows: rows.map((row) => {
        const [label, control] = [...row.children];
        const box = row.getBoundingClientRect();
        const style = getComputedStyle(row);
        const left = box.left + Number.parseFloat(style.paddingLeft);
        const right = box.right - Number.parseFloat(style.paddingRight);
        const labelBox = label!.getBoundingClientRect();
        const controlBox = control?.getBoundingClientRect();
        const overlaps =
          controlBox !== undefined &&
          controlBox.left < labelBox.right - 0.5 &&
          controlBox.top < labelBox.bottom - 0.5 &&
          labelBox.top < controlBox.bottom - 0.5;
        // A switch's thumb may stand a pixel proud of its track.
        const spills = [...row.querySelectorAll('*')].some((element) => {
          const rect = element.getBoundingClientRect();
          if (rect.width === 0) return false;
          return rect.left < left - 2 || rect.right > right + 2;
        });
        const title = label!.firstElementChild!;
        const range = document.createRange();
        range.selectNodeContents(title);
        const titleLines = new Set(
          [...range.getClientRects()].map((rect) => Math.round(rect.top))
        ).size;
        return {
          label: title.textContent ?? '',
          titleLines,
          hasDescription:
            (label!.children[1]?.getClientRects().length ?? 0) > 0,
          labelWidth: Math.round(labelBox.width),
          stacked:
            controlBox !== undefined && controlBox.top >= labelBox.bottom,
          controlSpansRow:
            controlBox !== undefined && controlBox.width >= right - left - 1,
          overlaps,
          spills,
        };
      }),
    };
  });
}

async function expectCleanLayout(page: Page, where: string) {
  const layout = await settingsRowLayout(page);
  expect(layout.pageScrolls, where).toBe(false);
  expect(layout.rows.length, where).toBeGreaterThan(0);
  for (const row of layout.rows) {
    const at = `${row.label} on ${where}`;
    expect(row.overlaps, at).toBe(false);
    expect(row.spills, at).toBe(false);
    expect(row.titleLines, at).toBe(1);
    // A description beside its control keeps a readable width.
    if (row.hasDescription && !row.stacked)
      expect(row.labelWidth, at).toBeGreaterThanOrEqual(150);
  }
  return layout;
}

/** Side by side where the link-sharing options fit, a dropdown elsewhere. */
async function expectLinkSharing(page: Page, sideBySide: boolean) {
  await expect(
    page.getByRole('radiogroup', { name: 'Default link sharing scope' })
  ).toBeVisible({ visible: sideBySide });
  await expect(
    page.getByRole('button', { name: /Default link sharing scope/ })
  ).toBeVisible({ visible: !sideBySide });
}

// A pane at the split minimum, a half-screen split, either side of where the
// link-sharing options switch to side by side, and a full page.
for (const width of [400, 560, 719, 720, 1000])
  test(`Team › General lays out cleanly in a ${width}px pane`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
    await openFixture(page, 'general', width);
    // Attached, not visible: a squeezed label can be drawn zero wide.
    await page
      .getByText('Default link sharing', { exact: true })
      .waitFor({ state: 'attached' });
    await expectCleanLayout(page, `${width}px pane`);
    await expectLinkSharing(page, width >= 720);
  });

test('a stacked Volume control spans its row in a narrow pane', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await openFixture(page, 'sounds', 400);
  await expect(page.getByRole('slider', { name: 'Volume' })).toBeVisible();
  const layout = await expectCleanLayout(page, '400px pane');
  const volume = layout.rows.find((row) => row.label === 'Volume');
  expect(volume?.stacked).toBe(true);
  expect(volume?.controlSpansRow).toBe(true);
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('Team › General stacks its rows and offers link sharing as a dropdown', async ({
    page,
  }) => {
    await openFixture(page, 'general');
    await page
      .getByText('Default link sharing', { exact: true })
      .waitFor({ state: 'attached' });
    await expectCleanLayout(page, 'phone');
    await expectLinkSharing(page, false);
  });

  test('the stacked Volume control spans its row', async ({ page }) => {
    await openFixture(page, 'sounds');
    await expect(page.getByRole('slider', { name: 'Volume' })).toBeVisible();
    const layout = await expectCleanLayout(page, 'phone');
    const volume = layout.rows.find((row) => row.label === 'Volume');
    expect(volume?.stacked).toBe(true);
    expect(volume?.controlSpansRow).toBe(true);
  });
});
