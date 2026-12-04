import { expect, test } from '@playwright/test';

test('the Delete confirmation names its items while their previews are still loading', async ({
  page,
}) => {
  // No backend answers, the dev proxy included: every preview stays
  // pending, as when the local cache and the network are slow.
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    )
      await route.continue();
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  let previewRequested = false;
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.endsWith('/soup/graphql'))
      previewRequested = true;
  });
  await page.goto('/src/features/entity/browser-test/delete-dialog.html');

  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible({ timeout: 60_000 });
  await expect.poll(() => previewRequested).toBe(true);
  await expect(dialog.getByText('Plan the offsite')).toBeVisible();
  await expect(dialog.getByText('Offsite notes')).toBeVisible();
});
