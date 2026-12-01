import { expect, type Page, test } from '@playwright/test';

const SCREENSHOTS = process.env.CREATE_FROM_PICKER_SCREENSHOT_DIR;

async function snap(page: Page, name: string, projectName: string) {
  if (!SCREENSHOTS) return;
  await page.screenshot({ path: `${SCREENSHOTS}/${projectName}-${name}.png` });
}

test.beforeEach(async ({ page }) => {
  await page.route('**/*', async (route) => {
    if (new URL(route.request().url()).hostname === '127.0.0.1')
      await route.continue();
    else await route.fulfill({ status: 401, body: '{}' });
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto('/');
  await expect(page.getByRole('button', { name: /Project/ })).toBeVisible({
    timeout: 60_000,
  });
});

test('a typed name no project has is created, selected and listed', async ({
  page,
}, info) => {
  await page.getByRole('button', { name: /Project/ }).click();
  const search = page.getByLabel('Change project...');
  await expect(page.getByText('Launch plan')).toBeVisible();
  await expect(page.getByText('New project')).toBeVisible();
  await snap(page, 'picker', info.project.name);

  await search.fill('Website refresh');
  const create = page.getByText('Create project “Website refresh”');
  await expect(create).toBeVisible();
  await snap(page, 'typed', info.project.name);

  await create.click();
  await expect(page.getByText('Creating…')).toBeVisible();
  await expect(page.getByTestId('project')).toHaveText('project-3');
  await expect(page.getByTestId('creates')).toHaveText('Website refresh');
  await expect(search).toBeHidden();
  await snap(page, 'created', info.project.name);

  // Reopened, the picker lists it with the others and offers no second one.
  await page.getByRole('button', { name: 'Change Project' }).click();
  const rows = page.locator('[data-entity-index]');
  await expect(rows.filter({ hasText: 'Website refresh' })).toBeVisible();
  await page.getByLabel('Change project...').fill('website refresh');
  await expect(rows).toHaveCount(1);
  await expect(page.getByText(/Create project/)).toBeHidden();
});

for (const move of ['keyboard', 'hover'] as const) {
  test(`a create row reached by ${move} keeps Enter as a page lands above it`, async ({
    page,
  }, info) => {
    test.skip(
      move === 'hover' && info.project.name === 'phone',
      'Touch has no hover.'
    );
    await page.getByRole('button', { name: /Project/ }).click();
    const search = page.getByLabel('Change project...');
    await search.fill('Road');
    const create = page.getByText('Create project “Road”');
    await expect(create).toBeVisible();
    if (move === 'keyboard') await search.press('ArrowDown');
    else await create.hover();

    await page.evaluate(() => window.listLaterProject('Roadmap 2027'));
    await expect(
      page.locator('[data-entity-index]').filter({ hasText: 'Roadmap 2027' })
    ).toBeVisible();
    await search.press('Enter');

    await expect(page.getByTestId('creates')).toHaveText('Road');
    // The fourth project listed, after the later page's.
    await expect(page.getByTestId('project')).toHaveText('project-4');
  });
}

test('an existing name offers no creation', async ({ page }) => {
  await page.getByRole('button', { name: /Project/ }).click();
  await page.getByLabel('Change project...').fill('hiring');
  await expect(page.getByText('Hiring')).toBeVisible();
  await expect(page.getByText(/Create project/)).toBeHidden();
  await expect(page.getByText('New project')).toBeHidden();
});

test('New project opens the composer and selects the project it creates', async ({
  page,
}, info) => {
  await page.getByRole('button', { name: /Project/ }).click();
  await page.getByText('New project').click();

  const name = page.getByLabel('Project name');
  await expect(name).toBeVisible();
  await expect(page.getByLabel('Change project...')).toBeHidden();
  await name.fill('Fail on purpose');
  await snap(page, 'composer', info.project.name);
  await page.getByRole('button', { name: 'Create Project' }).click();

  // A refused create keeps the composer open with the draft and the reason.
  await expect(
    page.getByText('A project with this name could not be created.')
  ).toBeVisible();
  await expect(name).toHaveValue('Fail on purpose');
  await expect(name).toHaveCount(1);
  await snap(page, 'composer-failed', info.project.name);

  await name.fill('Customer onboarding');
  await page.getByRole('button', { name: 'Create Project' }).click();
  await expect(name).toBeHidden();
  await expect(page.getByTestId('project')).toHaveText('project-3');
  await expect(page.getByTestId('creates')).toHaveText(
    'Fail on purpose|Customer onboarding'
  );
  await snap(page, 'composer-created', info.project.name);
});
