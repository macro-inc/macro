import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/task-status-settings/index.html';

async function open(
  page: Page,
  query = '',
  size = { width: 1280, height: 1800 }
) {
  await page.setViewportSize(size);
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(`${fixture}${query}`);
}

const card = (page: Page, index: number) =>
  page.locator('[data-settings-target="task-statuses"]').nth(index);
const footerSave = (page: Page, index: number) =>
  card(page, index).getByRole('button', { name: 'Save', exact: true });

test('a renamed status shows its dot and the card footer, and Cancel puts it back', async ({
  page,
}) => {
  await open(page);
  const team = card(page, 0);
  await expect(footerSave(page, 0)).toHaveCount(0);

  await team.getByRole('button', { name: 'Rename In Progress' }).click();
  const name = team.getByRole('textbox', { name: 'Name' });
  await expect(name).toBeFocused();
  await name.fill('Doing');
  await name.press('Enter');

  await expect(team.getByText('Doing')).toBeVisible();
  await expect(team.getByRole('img', { name: 'Unsaved change' })).toHaveCount(
    1
  );
  // Each card keeps its own draft: Yours has no footer.
  await expect(footerSave(page, 0)).toBeVisible();
  await expect(footerSave(page, 1)).toHaveCount(0);

  await team.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(team.getByText('In Progress')).toBeVisible();
  await expect(footerSave(page, 0)).toHaveCount(0);
});

test('adding a status shows no footer until it has a name, and an abandoned row goes away', async ({
  page,
}) => {
  await open(page);
  const team = card(page, 0);
  await team.getByRole('button', { name: 'Add status to Started' }).click();
  const name = team.getByRole('textbox', { name: 'Name' });
  await expect(name).toBeFocused();
  await expect(footerSave(page, 0)).toHaveCount(0);

  await name.press('Escape');
  await expect(team.getByRole('textbox', { name: 'Name' })).toHaveCount(0);
  await expect(footerSave(page, 0)).toHaveCount(0);

  await team.getByRole('button', { name: 'Add status to Started' }).click();
  await team.getByRole('textbox', { name: 'Name' }).fill('Blocked');
  await expect(footerSave(page, 0)).toBeVisible();
  await footerSave(page, 0).click();
  await expect(footerSave(page, 0)).toHaveCount(0);
  await expect(
    team.getByRole('button', { name: 'Rename Blocked' })
  ).toBeVisible();
});

test('the only Unstarted and Completed statuses cannot be deleted; Backlog can empty', async ({
  page,
}) => {
  await open(page);
  const yours = card(page, 1);
  await expect(
    yours.getByRole('button', { name: 'Delete Completed' })
  ).toBeDisabled();

  await yours.getByRole('button', { name: 'Delete Backlog' }).click();
  await yours.getByRole('button', { name: 'Delete Someday' }).click();
  await expect(
    yours.locator('[data-status-category="backlog"] [data-status-row]')
  ).toHaveCount(0);
  await expect(
    yours.getByRole('button', { name: 'Add status to Backlog' })
  ).toBeVisible();
  await expect(footerSave(page, 1)).toBeVisible();
});

test('a failed save keeps the draft and shows the error in the footer', async ({
  page,
}) => {
  await open(page);
  const team = card(page, 0);
  await page.getByRole('button', { name: 'Fail saves' }).click();
  await team.getByRole('button', { name: 'Rename Canceled' }).click();
  await team.getByRole('textbox', { name: 'Name' }).fill('Dropped');
  await team.getByRole('textbox', { name: 'Name' }).press('Enter');
  await footerSave(page, 0).click();
  await expect(team.getByRole('alert')).toHaveText(
    'Could not save your task statuses.'
  );
  await expect(team.getByText('Dropped')).toBeVisible();

  await page.getByRole('button', { name: 'Fail saves' }).click();
  await footerSave(page, 0).click();
  await expect(footerSave(page, 0)).toHaveCount(0);
  await expect(team.getByText('Dropped')).toBeVisible();
});

test('leaving with unsaved changes asks Keep editing, Discard or Save', async ({
  page,
}) => {
  await open(page);
  const yours = card(page, 1);
  await yours.getByRole('button', { name: 'Rename Someday' }).click();
  await yours.getByRole('textbox', { name: 'Name' }).fill('Later');
  await yours.getByRole('textbox', { name: 'Name' }).press('Enter');

  await page.getByRole('button', { name: 'Leave page' }).click();
  const dialog = page.getByRole('dialog', {
    name: 'Save task status changes?',
  });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Keep editing' }).click();
  await expect(page.getByLabel('Left')).toHaveText('false');
  await expect(yours.getByText('Later')).toBeVisible();

  await page.getByRole('button', { name: 'Fail saves' }).click();
  await page.getByRole('button', { name: 'Leave page' }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByRole('alert')).toHaveText(
    'Could not save your task statuses.'
  );

  await dialog.getByRole('button', { name: 'Discard' }).click();
  await expect(page.getByLabel('Left')).toHaveText('true');
  await expect(yours.getByText('Someday')).toBeVisible();
});

test('a status reorders with the arrow keys and by dragging its handle', async ({
  page,
}) => {
  await open(page);
  const yours = card(page, 1);
  const started = yours.locator(
    '[data-status-category="started"] [data-status-row]'
  );
  await yours
    .getByRole('button', { name: /^Move Waiting on me\./ })
    .press('ArrowUp');
  await expect(started.nth(1)).toContainText('Waiting on me');

  const handle = yours.getByRole('button', { name: /^Move Waiting on me\./ });
  const target = started.nth(0);
  await yours.getByText('Waiting on me').hover();
  const from = await handle.boundingBox();
  const to = await target.boundingBox();
  if (!from || !to) throw new Error('Rows are not laid out');
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(from.x + from.width / 2, to.y + 4, { steps: 8 });
  await page.mouse.up();
  await expect(started.nth(0)).toContainText('Waiting on me');
  await expect(footerSave(page, 1)).toBeVisible();
});

test('a member sees the team card locked and Yours editable', async ({
  page,
}) => {
  await open(page, '?member');
  await expect(
    page.getByText('Only team admins can edit these statuses')
  ).toBeVisible();
  await expect(
    card(page, 0).getByRole('button', { name: /^Add status/ })
  ).toHaveCount(0);
  await expect(
    card(page, 0).getByRole('button', { name: /^Rename/ })
  ).toHaveCount(0);
  await expect(
    card(page, 1).getByRole('button', { name: /^Add status/ })
  ).toHaveCount(5);
});

test('without a team there is one card, with no labels', async ({ page }) => {
  await open(page, '?no-team');
  await expect(
    page.locator('[data-settings-target="task-statuses"]')
  ).toHaveCount(1);
  await expect(page.getByText('Yours', { exact: true })).toHaveCount(0);
});

test('on a phone a status opens its own page, and the only Unstarted status says why it stays', async ({
  page,
}) => {
  await open(page, '?phone', { width: 390, height: 844 });
  const yours = card(page, 1);
  await yours.getByRole('button', { name: 'Edit Not Started' }).click();
  await expect(
    page.getByRole('button', { name: 'Delete status' })
  ).toBeDisabled();
  await expect(page.getByText('This category needs a status')).toBeVisible();

  await page.getByRole('textbox', { name: 'Name' }).fill('To do');
  await page.getByRole('button', { name: 'Task statuses' }).click();
  await expect(yours.getByText('To do')).toBeVisible();
  await expect(footerSave(page, 1)).toBeVisible();
});

test('on a phone tapping a saved status’s category says why it stays', async ({
  page,
}) => {
  await open(page, '?phone', { width: 390, height: 844 });
  const yours = card(page, 1);
  await yours.getByRole('button', { name: 'Edit Someday' }).click();
  const category = page.getByRole('button', { name: 'Category' });
  await expect(category).toHaveText('Backlog');
  await expect(page.getByText('A saved status keeps its category')).toHaveCount(
    0
  );
  // Playwright won't click an aria-disabled control; a real tap still lands.
  await category.click({ force: true });
  await expect(
    page.getByText('A saved status keeps its category')
  ).toBeVisible();
  await expect(category).toHaveAccessibleDescription(
    'A saved status keeps its category'
  );
  await expect(page.getByRole('listbox')).toHaveCount(0);
});

test('on a phone a new status left without a name is not kept', async ({
  page,
}) => {
  await open(page, '?phone', { width: 390, height: 844 });
  const yours = card(page, 1);
  await yours.getByRole('button', { name: 'Add status to Started' }).click();
  await expect(page.getByRole('textbox', { name: 'Name' })).toBeVisible();
  await page.getByRole('button', { name: 'Task statuses' }).click();
  await expect(
    yours.locator('[data-status-category="started"] [data-status-row]')
  ).toHaveCount(3);
  await expect(footerSave(page, 1)).toHaveCount(0);
});

test('on a phone Delete status removes the status, and Cancel brings it back', async ({
  page,
}) => {
  await open(page, '?phone', { width: 390, height: 844 });
  const yours = card(page, 1);
  await yours.getByRole('button', { name: 'Edit Someday' }).click();
  await page.getByRole('button', { name: 'Delete status' }).click();
  await expect(yours.getByText('Someday')).toHaveCount(0);
  await expect(page.getByRole('textbox', { name: 'Name' })).toHaveCount(0);

  await yours.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(yours.getByText('Someday')).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Name' })).toHaveCount(0);
});

test('the footer sticks to the bottom while the card’s end is below the fold', async ({
  page,
}) => {
  await open(page, '', { width: 1280, height: 600 });
  const team = card(page, 0);
  await team.getByRole('button', { name: 'Rename Backlog' }).click();
  await team.getByRole('textbox', { name: 'Name' }).fill('Icebox');
  await team.getByRole('textbox', { name: 'Name' }).press('Enter');
  await expect(footerSave(page, 0)).toBeInViewport();
});

test('a catalog that fails to load offers Retry', async ({ page }) => {
  await open(page, '?load-fails');
  await expect(
    page.getByText('Task statuses could not be loaded.').first()
  ).toBeVisible();
  await page.getByRole('button', { name: 'Retry' }).first().click();
  await expect(
    page.locator('[data-settings-target="task-statuses"]')
  ).toHaveCount(2);
});
