import { expect, type Page, test } from '@playwright/test';

const DECK = 'generated/kitchen-sink-financial.pptx';

type Rect = { x: number; y: number; width: number; height: number };

declare global {
  interface Window {
    /** The skeleton's parts as last laid out, and whether the slide had ink when it left. */
    skeletonProbe: {
      parts: Record<string, Rect>;
      seen: boolean;
      inkedWhenGone: number | null;
    };
  }
}

/** Records the skeleton's layout while it is up and the slide's ink the moment it goes. */
function probeSkeleton() {
  const inked = () => {
    const canvas = document.querySelector<HTMLCanvasElement>(
      '[data-testid="pptx-slide-canvas"]'
    );
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx || canvas.width < 2) return 0;
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    let count = 0;
    for (let i = 0; i < data.length; i += 4) if (data[i + 3] > 0) count++;
    return count / (data.length / 4);
  };
  window.skeletonProbe = { parts: {}, seen: false, inkedWhenGone: null };
  const probe = window.skeletonProbe;
  const record = () => {
    const skeleton = document.querySelector('[data-testid="pptx-loading"]');
    if (skeleton) {
      probe.seen = true;
      for (const part of skeleton.querySelectorAll<HTMLElement>(
        '[data-part]'
      )) {
        const r = part.getBoundingClientRect();
        probe.parts[part.dataset.part ?? ''] = {
          x: r.x,
          y: r.y,
          width: r.width,
          height: r.height,
        };
      }
    } else if (probe.seen && probe.inkedWhenGone === null) {
      probe.inkedWhenGone = inked();
    }
  };
  new MutationObserver(record).observe(document, {
    childList: true,
    subtree: true,
  });
}

async function rect(page: Page, selector: string): Promise<Rect> {
  const box = await page.locator(selector).first().boundingBox();
  if (!box) throw new Error(`${selector} is not visible.`);
  return box;
}

function expectSameRect(actual: Rect, expected: Rect, part: string) {
  for (const key of ['x', 'y', 'width', 'height'] as const)
    expect(
      Math.abs(actual[key] - expected[key]),
      `${part} ${key}: editor ${actual[key]}, skeleton ${expected[key]}`
    ).toBeLessThanOrEqual(1);
}

for (const viewport of [
  { name: 'desktop', width: 1440, height: 900 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`the skeleton holds the editor's layout until the first slide paints (${viewport.name})`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.addInitScript(probeSkeleton);
    await page.goto(`/?deck=${encodeURIComponent(DECK)}`);

    await expect(page.getByTestId('pptx-editor')).toBeVisible();
    await expect(page.getByTestId('pptx-slide-canvas')).toBeVisible();
    await expect(page.getByTestId('pptx-loading')).toHaveCount(0);
    const probe = await page.evaluate(() => window.skeletonProbe);
    expect(probe.seen).toBe(true);
    // The slide was already drawn when the skeleton left.
    expect(probe.inkedWhenGone).toBeGreaterThan(0.5);

    expectSameRect(
      await rect(page, '[data-testid="pptx-toolbar"]'),
      probe.parts.ribbon,
      'ribbon'
    );
    expectSameRect(
      await rect(page, '[data-testid="pptx-slide-rail"]'),
      probe.parts.rail,
      'rail'
    );
    expectSameRect(
      await rect(page, '[data-testid="pptx-slide-canvas"]'),
      probe.parts.slide,
      'slide'
    );
    expectSameRect(
      await rect(page, '[data-testid="pptx-notes"] >> xpath=..'),
      probe.parts.notes,
      'notes'
    );
    expectSameRect(
      await rect(page, '[data-testid="pptx-statusbar"]'),
      probe.parts.status,
      'status'
    );
  });
}

test('a deck that fails to open leaves no skeleton behind', async ({
  page,
}) => {
  await page.route(`**/corpus/${DECK}`, (route) =>
    route.fulfill({ status: 200, body: 'not a presentation' })
  );
  await page.goto(`/?deck=${encodeURIComponent(DECK)}`);
  // The fixture shows why the deck could not be opened in its place.
  await expect(page.locator('main .text-failure')).toBeVisible();
  await expect(page.getByTestId('pptx-loading')).toHaveCount(0);
});
