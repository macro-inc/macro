import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/pipeline-assignee-picker/index.html';
const evidenceDir = process.env.EVIDENCE_DIR;

const OWN_NAME = { first_name: 'Morgan', last_name: 'Reyes' };

async function setupRoutes(
  page: Page,
  ownName: { first_name: string; last_name: string } = OWN_NAME
) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/user/name', (route) =>
    route.fulfill({
      json: { id: '00000000-0000-4000-8000-000000000001', ...ownName },
    })
  );
  await page.route('**/user/legacy_user_permissions', (route) =>
    route.fulfill({
      json: {
        userId: 'macro|morgan@example.com',
        email: 'morgan@example.com',
        name: '',
        permissions: [],
        licenseStatus: 'active',
        tutorialComplete: true,
        isAgent: false,
        hasChromeExt: false,
        hasTrialed: false,
        aiDataConsent: false,
        referralCode: '',
      },
    })
  );
}

async function capture(page: Page, name: string) {
  if (!evidenceDir) return;
  await page.screenshot({ path: join(evidenceDir, name), fullPage: false });
}

test('desktop: shows signed-in user first without typing and selects via arrow keys and Enter', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await setupRoutes(page);
  await page.goto(fixture);

  const cellButton = page.getByRole('button', { name: /Unassigned/ });
  await expect(cellButton).toBeVisible();
  await cellButton.click();

  const items = page.locator('[data-mention-item="user"]');
  await expect(items).toHaveCount(3);
  await expect(items.nth(0)).toContainText('Morgan Reyes');
  await expect(items.nth(0)).toContainText('morgan@example.com');
  await expect(items.nth(0)).not.toContainText('(you)');
  await expect(items.nth(1)).toContainText('Seamus Edson');
  await expect(items.nth(2)).toContainText('Sean Aye');
  await capture(page, 'desktop-picker-open.png');

  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');

  await expect(page.getByTestId('selected-owner-id')).toHaveText(
    'macro|morgan@example.com'
  );
  await expect(page.getByTestId('selected-owner-label')).toHaveText(
    'Morgan Reyes'
  );
  await capture(page, 'desktop-picker-selected.png');

  // Typing a teammate filters out the signed-in user and selects the match.
  await page.getByRole('button', { name: /Morgan Reyes/ }).click();
  await expect(items.nth(0)).toContainText('Morgan Reyes');
  await page.keyboard.type('Seamus');
  await expect(items).toHaveCount(1);
  await expect(items.nth(0)).toContainText('Seamus Edson');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('selected-owner-id')).toHaveText(
    'macro|seamus@example.com'
  );

  // Escape dismisses without changing the saved assignee.
  await page.getByRole('button', { name: /Seamus Edson/ }).click();
  await expect(items.nth(0)).toContainText('Morgan Reyes');
  await page.keyboard.press('Escape');
  await expect(items).toHaveCount(0);
  await expect(page.getByTestId('selected-owner-id')).toHaveText(
    'macro|seamus@example.com'
  );
});

test('desktop: names the signed-in user by the part of their name they set', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await setupRoutes(page, { first_name: 'N/A', last_name: 'Reyes' });
  await page.goto(fixture);

  await page.getByRole('button', { name: /Unassigned/ }).click();

  const items = page.locator('[data-mention-item="user"]');
  await expect(items).toHaveCount(3);
  await expect(items.nth(0)).toContainText('Reyes');
  await expect(items.nth(0)).toContainText('morgan@example.com');
  await expect(items.nth(0)).not.toContainText('N/A');
  await expect(items.nth(1)).toContainText('Seamus Edson');
});

test.describe('phone viewport', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('phone: shows signed-in user first without typing and selects via arrow keys and Enter', async ({
    page,
  }) => {
    await setupRoutes(page);
    await page.goto(fixture);

    const cellButton = page.getByRole('button', { name: /Unassigned/ });
    await expect(cellButton).toBeVisible();
    await cellButton.tap();

    const items = page.locator('[data-mention-item="user"]');
    await expect(items.first()).toBeVisible();
    await expect(items.nth(0)).toContainText('Morgan Reyes');
    await expect(items.nth(1)).toContainText('Seamus Edson');

    const menuBox = await page.locator('[data-holds-prompts]').boundingBox();
    expect(menuBox).not.toBeNull();
    expect(menuBox!.x).toBeGreaterThanOrEqual(0);
    expect(menuBox!.x + menuBox!.width).toBeLessThanOrEqual(390);
    await capture(page, 'phone-picker-open.png');

    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Enter');

    await expect(page.getByTestId('selected-owner-id')).toHaveText(
      'macro|morgan@example.com'
    );
    await expect(page.getByTestId('selected-owner-label')).toHaveText(
      'Morgan Reyes'
    );
    await capture(page, 'phone-picker-selected.png');
  });
});
