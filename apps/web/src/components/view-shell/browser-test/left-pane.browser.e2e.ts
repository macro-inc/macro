import { expect, type Page, test } from '@playwright/test';

/**
 * On wide touch (an unfolded foldable, a tablet) a titled view heads its left
 * pane with its name and a control that collapses the pane, so the open item
 * takes the width; the open item's first island brings the pane back.
 */

test.use({ hasTouch: true });

const FIXTURE = '/src/components/view-shell/browser-test/touch-sidebar.html';

const hide = (page: Page) =>
  page.getByRole('button', { name: 'Hide side pane' });
const show = (page: Page) =>
  page.getByRole('button', { name: 'Show side pane' });

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 844 });
});

test('a collection list collapses beside an open item and comes back', async ({
  page,
}) => {
  test.setTimeout(120000);
  await page.goto(`${FIXTURE}?workspace`);
  const listFrame = page.locator('[data-view-shell-list]');
  const detail = page.locator('[data-view-shell-detail]');
  const header = listFrame.locator('[data-mobile-list-header]');
  const title = header.locator('[data-view-shell-pane-title]');
  await expect(title).toHaveText('All items');
  // The view's name follows Show sidebar in the list's own floating row.
  const toggle = (await header
    .locator('[data-view-sidebar-toggle="expand"]')
    .boundingBox())!;
  const titleBox = (await title.boundingBox())!;
  expect(titleBox.x).toBeGreaterThanOrEqual(toggle.x + toggle.width);
  expect(
    Math.abs(titleBox.y + titleBox.height / 2 - toggle.y - toggle.height / 2)
  ).toBeLessThan(1);
  // The list fills the pane and scrolls beneath that row.
  const headerBox = (await header.boundingBox())!;
  const headerBottom = headerBox.y + headerBox.height;
  const scroller = page.getByTestId('workspace-list');
  expect((await scroller.boundingBox())!.y).toBe(0);
  const firstRow = page.locator('[data-workspace-row="0"]');
  expect((await firstRow.boundingBox())!.y).toBeGreaterThanOrEqual(
    headerBottom
  );
  await scroller.evaluate((element) => element.scrollTo(0, 120));
  await expect
    .poll(async () => (await firstRow.boundingBox())!.y)
    .toBeLessThan(headerBottom);
  await scroller.evaluate((element) => element.scrollTo(0, 0));

  // The title names the view chosen in the sidebar sheet.
  await header.locator('[data-view-sidebar-toggle="expand"]').tap();
  const recent = page.getByRole('button', { name: 'Recent items' });
  await recent.tap();
  await expect(title).toHaveText('Recent items');
  await expect(recent).toBeHidden();

  // With nothing open the list holds the only next step: it stays.
  await expect(hide(page)).toHaveCount(0);

  await page.locator('[data-workspace-row="3"]').tap();
  const draft = page.getByRole('textbox', { name: 'Preview draft' });
  await draft.fill('Keep this draft');
  await hide(page).tap();
  await expect(listFrame).toBeHidden();
  // Focus moves to the control that brings the list back.
  await expect(show(page)).toBeFocused();
  expect((await detail.boundingBox())!.x).toBe(0);
  expect((await detail.boundingBox())!.width).toBe(1000);
  await expect(draft).toHaveValue('Keep this draft');

  // Show side pane leads the item's top bar.
  await expect
    .poll(() =>
      page.evaluate(() => {
        const expand = document.querySelector(
          '[data-view-shell-left-pane-toggle="expand"]'
        );
        const heading = [
          ...document.querySelectorAll('[data-view-shell-top-bar] span'),
        ].find((element) => element.textContent === 'Preview 3');
        if (!expand || !heading) return false;
        return (
          expand.getBoundingClientRect().right <=
          heading.getBoundingClientRect().left
        );
      })
    )
    .toBe(true);

  // The choice is saved for the view.
  await page.reload();
  await page.locator('[data-workspace-row="3"]').tap();
  await expect(listFrame).toBeHidden();
  await show(page).tap();
  await expect(listFrame).toBeVisible();
  expect((await listFrame.boundingBox())!.width).toBe(403);
  await expect(hide(page)).toBeVisible();
  await expect(hide(page)).toBeFocused();
  await expect(show(page)).toHaveCount(0);
});

test('a collapsed collection list returns when nothing is open', async ({
  page,
}) => {
  test.setTimeout(120000);
  await page.goto(`${FIXTURE}?workspace`);
  const listFrame = page.locator('[data-view-shell-list]');
  await page.locator('[data-workspace-row="1"]').tap();
  await hide(page).tap();
  await expect(listFrame).toBeHidden();
  // The open item goes away, as when it's archived or deleted.
  await page.getByRole('button', { name: 'Close preview' }).tap();
  await expect(listFrame).toBeVisible();
  await expect(page.locator('[data-view-shell-detail]')).toContainText(
    'Select an item to preview'
  );
});

test('a docked list aside collapses beside an open conversation and comes back', async ({
  page,
}) => {
  test.setTimeout(120000);
  await page.goto(`${FIXTURE}?channels`);
  const navigation = page.getByRole('complementary', {
    name: 'Chat navigation',
  });
  const aside = page.locator('[data-view-shell-aside]');
  const header = aside.locator('[data-mobile-list-header]');
  // Chat names no view: its row holds only Hide side pane.
  await expect(header).toBeVisible();
  await expect(header.locator('[data-view-shell-pane-title]')).toHaveCount(0);
  // The feed starts below the row and scrolls beneath it.
  const headerBox = (await header.boundingBox())!;
  const headerBottom = headerBox.y + headerBox.height;
  const feed = page.getByTestId('channel-scroll');
  expect((await feed.boundingBox())!.y).toBe(0);
  const firstRow = page.locator('[data-channel-row="0"]');
  expect((await firstRow.boundingBox())!.y).toBeGreaterThanOrEqual(
    headerBottom
  );
  await feed.evaluate((element) => element.scrollTo(0, 80));
  await expect
    .poll(async () => (await firstRow.boundingBox())!.y)
    .toBeLessThan(headerBottom);
  await feed.evaluate((element) => element.scrollTo(0, 0));
  await expect(hide(page)).toHaveCount(0);

  await navigation
    .getByRole('button', { name: 'Conversation 2', exact: true })
    .tap();
  const preview = page.getByTestId('channel-preview');
  await expect(preview).toHaveText('Conversation 2 preview');
  await hide(page).tap();
  await expect(navigation).toBeHidden();
  // Measured together: the conversation widens as the aside leaves.
  await expect
    .poll(() =>
      page.evaluate(() => {
        const expand = document.querySelector(
          '[data-view-shell-left-pane-toggle="expand"]'
        );
        const menu = [...document.querySelectorAll('button')].find(
          (button) => button.textContent === 'Channel menu'
        );
        if (!expand || !menu) return false;
        return (
          expand.getBoundingClientRect().right <=
          menu.getBoundingClientRect().left
        );
      })
    )
    .toBe(true);
  await show(page).tap();
  await expect(navigation).toBeVisible();
  await expect(preview).toHaveText('Conversation 2 preview');
});

test('folded, the list names its view beside Show sidebar and has no collapse control', async ({
  page,
}) => {
  await page.setViewportSize({ width: 466, height: 678 });
  await page.goto(`${FIXTURE}?workspace`);
  await expect(page.locator('[data-workspace-row="0"]')).toBeVisible();
  const header = page.locator('[data-mobile-list-header]');
  const title = header.locator('[data-view-shell-pane-title]');
  await expect(title).toHaveText('All items');
  const toggle = (await header
    .getByRole('button', { name: 'Show sidebar' })
    .boundingBox())!;
  const titleBox = (await title.boundingBox())!;
  expect(titleBox.x).toBeGreaterThanOrEqual(toggle.x + toggle.width);
  await expect(hide(page)).toHaveCount(0);
  await page.locator('[data-workspace-row="0"]').tap();
  await expect(hide(page)).toHaveCount(0);
  await expect(show(page)).toHaveCount(0);
});

test('folding with an item open in a hosted header keeps the way back to the list', async ({
  page,
}) => {
  test.setTimeout(120000);
  await page.goto(`${FIXTURE}?workspace&hosted`);
  const listFrame = page.locator('[data-view-shell-list]');
  const back = page.getByRole('button', { name: 'Back' });
  await page.locator('[data-workspace-row="3"]').tap();
  await hide(page).tap();
  await expect(listFrame).toBeHidden();
  // Beside the list there is nothing to go back to.
  await expect(back).toHaveCount(0);

  await page.setViewportSize({ width: 466, height: 678 });
  await expect(back).toBeVisible();
  await back.tap();
  await expect(page.locator('[data-workspace-row="3"]')).toBeVisible();
});
