import { expect, test } from '@playwright/test';

test('lists a Macro tab, attaches, hears it live and attaches again after its reload', async ({
  context,
}) => {
  const devtools = await context.newPage();
  await devtools.goto('/devtools.html');
  await expect(
    devtools.getByText('No Macro tab has devtools on.')
  ).toBeVisible();

  const app = await context.newPage();
  await app.goto('/tests/ui/devtools/remote/app.html');
  const tabId = await app.evaluate(() => window.devtoolsRemoteApp.tabId);

  await devtools.getByRole('button', { name: 'Macro tab fixture' }).click();
  await devtools.getByRole('tab', { name: 'Remote fixture' }).click();
  const panel = devtools.getByRole('tabpanel');
  await expect(panel).toContainText('"loads": 1');
  expect(new URL(devtools.url()).searchParams.get('attach')).toBe(tabId);

  await devtools.addScriptTag({
    type: 'module',
    url: '/tests/ui/devtools/remote/probe.ts',
  });
  await devtools.evaluate((id) => window.devtoolsRemoteProbe.listen(id), tabId);
  await app.evaluate(() => window.devtoolsRemoteApp.report('saved'));
  await expect
    .poll(() => devtools.evaluate(() => window.devtoolsRemoteProbe.heard))
    .toEqual(['saved']);

  // The action reloads the Macro tab. The tab keeps its id, says hello
  // again, and the page reads the new load without a click.
  expect(
    await devtools.evaluate(() => window.devtoolsRemoteProbe.act('reload'))
  ).toBe('reloading');
  await expect(panel).toContainText('"loads": 2');
  await expect(devtools.getByRole('status')).toBeHidden();

  await app.close({ runBeforeUnload: true });
  await expect(devtools.getByRole('status')).toContainText(
    'The Macro tab closed or is reloading.'
  );
});

test('pops out to the devtools page for this tab and minimizes the window', async ({
  context,
  page,
}) => {
  await page.goto('/tests/ui/devtools/index.html');

  const opened = context.waitForEvent('page');
  await page.getByRole('button', { name: 'Open in a new window' }).click();
  const popup = await opened;

  const url = new URL(popup.url());
  expect(url.pathname).toBe('/devtools.html');
  expect(url.searchParams.get('attach')).toMatch(/^[0-9a-f-]{36}$/);
  await expect(page.getByTestId('floating-window-pill')).toBeVisible();
  // The fixture page runs no bridge, so nothing answers for its id.
  await expect(
    popup.getByText('Waiting for the Macro tab to answer.')
  ).toBeVisible();
});
