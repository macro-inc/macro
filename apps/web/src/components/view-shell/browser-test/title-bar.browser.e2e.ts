import { expect, type Locator, test } from '@playwright/test';

const fixture = '/src/components/view-shell/browser-test/title-bar.html';

// `trafficLightPosition` (y: 20) in the Tauri macOS config puts the centers
// of the window buttons 22px below the top of the window.
const TRAFFIC_LIGHT_CENTER = 22;

async function centerY(locator: Locator) {
  const box = await locator.boundingBox();
  expect(box).toBeTruthy();

  return box!.y + box!.height / 2;
}

test('centers every title bar control on the macOS traffic lights', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 400 });
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture, { waitUntil: 'networkidle' });
  expect(pageErrors).toEqual([]);

  const bar = page.locator('[data-desktop-title-bar]');
  await expect(bar).toBeVisible();
  const top = (await bar.boundingBox())!.y;

  const controls = [
    page.getByRole('button', { name: 'Go Back' }),
    page.getByRole('button', { name: 'Go Forward' }),
    page.getByRole('tab', { name: 'Home' }),
    page.getByRole('tab', { name: 'Inbox' }),
    page.getByRole('button', { name: 'New Tab' }),
    page.getByRole('button', { name: 'New split below' }),
    page.getByRole('button', { name: 'New split', exact: true }),
  ];
  for (const control of controls) {
    await expect(control).toBeVisible();
    expect((await centerY(control)) - top).toBeCloseTo(TRAFFIC_LIGHT_CENTER, 0);
  }
});
