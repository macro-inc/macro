import { expect, type Page, test } from '@playwright/test';

const TASK_ID = '0198a1b2-c3d4-7e5f-8061-728394a5b6c7';
const ADDRESS = 'new@example.com';
const OUTSIDER = 'macro|freelancer@example.com';

/**
 * Answers the services the picker and Share read: only the freelancer has an
 * account, the viewer is in no team, and owns the task. Anything else is not
 * found, so no request leaves the page.
 */
async function scriptServices(page: Page) {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    // The dev server proxies the services under one prefix; the rest of
    // localhost is the app's own modules.
    const service =
      url.hostname !== 'localhost' || url.pathname.startsWith('/__macro_dev/');
    if (!service) return route.continue();
    const json = (body: unknown) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(body),
      });
    if (url.pathname.endsWith('/user/get_names')) {
      const { user_ids }: { user_ids: string[] } = route
        .request()
        .postDataJSON();
      return json({
        names: user_ids.includes(OUTSIDER)
          ? [{ id: OUTSIDER, first_name: 'Free', last_name: 'Lancer' }]
          : [],
      });
    }
    if (url.pathname.endsWith('/auth/team'))
      return route.fulfill({ status: 204, body: '' });
    if (url.pathname.endsWith(`/documents/${TASK_ID}`))
      return json({
        data: {
          documentMetadata: {
            documentId: TASK_ID,
            documentName: '[fixture] Task',
            documentVersionId: 1,
            owner: 'macro|ada@example.com',
          },
          userAccessLevel: 'owner',
        },
      });
    return route.fulfill({ status: 404, body: '' });
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
}

test.beforeEach(async ({ page }) => {
  await scriptServices(page);
  await page.goto('/src/features/property/browser-test/outside-assignee.html');
  await expect(
    page.getByRole('button', { name: 'Assignees', exact: true })
  ).toBeVisible({ timeout: 60_000 });
});

async function inviteTypedAddress(page: Page) {
  await expect(page.getByLabel('Add assignees...')).toBeFocused();
  await page.keyboard.type(ADDRESS);
  await page.getByText(`Invite ${ADDRESS}`).click();
}

test('an address with no account opens Share with it, and closing Share returns to the pill', async ({
  page,
}) => {
  const pill = page.getByRole('button', { name: 'Assignees', exact: true });
  await pill.click();
  await inviteTypedAddress(page);

  const share = page.getByRole('dialog', { name: 'Share: [fixture] Task' });
  await expect(share.getByRole('link', { name: ADDRESS })).toBeVisible();

  await share.getByRole('button', { name: 'Cancel' }).click();
  await expect(share).toBeHidden();
  await expect(pill).toBeFocused();
});

test('inside a hover card the invite opens Share on its own, which stays as the card closes', async ({
  page,
}) => {
  await page.getByText('Task preview').hover();
  const pill = page.getByRole('button', { name: 'Card assignees' });
  await pill.click();
  await inviteTypedAddress(page);

  const share = page.getByRole('dialog', { name: 'Share: [fixture] Task' });
  await expect(share.getByRole('link', { name: ADDRESS })).toBeVisible();
  await expect(pill).toBeHidden();
  await expect(share).toBeVisible();

  await share.getByRole('button', { name: 'Cancel' }).click();
  await expect(share).toBeHidden();
});

test('the bulk editor assigns someone outside the team by their whole address alone', async ({
  page,
}) => {
  const editor = page.getByRole('region', { name: 'Unassigned task' });
  const search = editor.getByLabel('Search assignees');

  await search.fill('freelancer@example');
  await expect(editor.getByText('No matching entities found')).toBeVisible();
  await search.fill('Freelancer@example.com');
  await editor.getByText('Free Lancer').click();

  await expect(editor.getByTestId('saved-assignees')).toHaveText(OUTSIDER);
});

test('the bulk editor says the typed address has no account, offering nothing to pick', async ({
  page,
}) => {
  const editor = page.getByRole('region', { name: 'Unassigned task' });
  await editor.getByLabel('Search assignees').fill(ADDRESS);

  await expect(
    editor.getByText(
      `${ADDRESS} isn’t on Macro yet. Share with them to invite them.`
    )
  ).toBeVisible();
  await expect(editor.getByRole('option')).toHaveCount(0);
  await expect(editor.getByTestId('saved-assignees')).toHaveText('');
});

test('the bulk editor says the typed address has no account above Clear all', async ({
  page,
}) => {
  const editor = page.getByRole('region', {
    name: 'Assigned task',
    exact: true,
  });
  await editor.getByLabel('Search assignees').fill(ADDRESS);

  await expect(editor.getByRole('status')).toHaveText(
    `${ADDRESS} isn’t on Macro yet. Share with them to invite them.`
  );
  await expect(editor.getByText('Clear all assignees')).toBeVisible();
  await expect(editor.getByTestId('saved-assignees')).toHaveText('');
});
