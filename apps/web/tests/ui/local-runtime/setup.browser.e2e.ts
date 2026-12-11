import { expect, test } from '@playwright/test';

test('sets up the preferred agent and opens a session with it', async ({
  page,
}) => {
  await page.goto('/tests/ui/local-runtime/index.html?scenario=happy');
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(dialog.getByText('Find an agent')).toBeVisible();
  await expect(dialog.getByText('@claude-code is ready')).toBeVisible();
  await expect(
    dialog.getByText('Sessions run in /Users/sample/Macro.')
  ).toBeVisible();

  await dialog.getByRole('button', { name: 'Start a session' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('status', { name: 'Preview action' })).toHaveText(
    'Opened @claude-code'
  );
});

test('shows where setup is while it links the computer', async ({ page }) => {
  await page.goto('/tests/ui/local-runtime/index.html?scenario=hold');
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(dialog.getByText('Found Claude Code')).toBeVisible();
  await expect(
    dialog.getByText('Linking this computer to your account…')
  ).toBeVisible();
  await expect(
    dialog.locator('li[aria-current="step"]', {
      hasText: 'Connect this computer',
    })
  ).toBeVisible();
});

test('recovers from a lost pairing with Try again', async ({ page }) => {
  await page.goto('/tests/ui/local-runtime/index.html?scenario=fail-once');
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(
    dialog.getByText('The pairing code expired before it was approved.')
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Try again' }).click();
  await expect(dialog.getByText('@claude-code is ready')).toBeVisible();
});

test('lets the user pick another agent before setting up', async ({ page }) => {
  await page.goto(
    '/tests/ui/local-runtime/index.html?scenario=happy&auto=false'
  );
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(
    dialog.getByText('Found Claude Code on this computer.')
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Options' }).click();
  await expect(dialog.getByLabel('Workspace folder')).toHaveValue(
    '/Users/sample/Macro'
  );
  await expect(dialog.getByText('Full access')).toBeVisible();
  await expect(
    dialog.getByRole('button', { name: 'Set up Claude Code' })
  ).toBeEnabled();
});

test('asks for an agent when none is installed', async ({ page }) => {
  await page.goto('/tests/ui/local-runtime/index.html?scenario=none');
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(
    dialog.getByRole('button', { name: 'Scan again' })
  ).toBeVisible();
});

test('explains a computer connected to another account, without retrying', async ({
  page,
}) => {
  await page.goto('/tests/ui/local-runtime/index.html?scenario=other-account');
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(
    dialog.getByText(
      'This computer is connected to another Macro account. Sign in with that account to run agents here.'
    )
  ).toBeVisible();
  await expect(
    dialog.locator('li', { hasText: 'Create your agent' })
  ).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Try again' })).toHaveCount(
    0
  );
});

test('connects this computer without making an agent, for the agent editor', async ({
  page,
}) => {
  await page.goto(
    '/tests/ui/local-runtime/index.html?scenario=happy&connect=true'
  );
  const dialog = page.getByRole('dialog', {
    name: 'Run agents on this computer',
  });
  await expect(dialog.getByText('This computer is connected')).toBeVisible();
  await expect(dialog.getByText('Create your agent')).toHaveCount(0);
  await expect(
    dialog.getByRole('button', { name: 'Start a session' })
  ).toHaveCount(0);
  // The open dialog hides the page's status line from the accessibility tree.
  await expect(
    page.getByRole('status', { name: 'Preview action', includeHidden: true })
  ).toHaveText('Connected harness-1');
});

test('composes and copies the agent-driven setup prompt across OS, Nix, and custom instructions', async ({
  page,
  context,
}) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('/tests/ui/local-runtime/index.html?view=install');

  const section = page.getByRole('region', { name: 'Set up with your agent' });
  await expect(section).toBeVisible();

  const preview = section.getByLabel('Prompt preview');
  await expect(preview).toContainText(
    'https://releases.macro.com/macrod/install.sh'
  );
  await expect(preview).toContainText('macrod service-unit install');
  await expect(preview).toContainText('macrod pair');
  await expect(preview).toContainText('macrod setup-mcp');
  await expect(preview).toContainText('/macro-rc');

  // Switching to Linux + Nix updates the prompt to declarative Nix modules.
  await section.locator('label', { hasText: 'Linux' }).click();
  await section.locator('label', { hasText: 'Nix' }).click();
  await expect(preview).toContainText('homeManagerModules.macrod');
  await expect(preview).toContainText('nixosModules.macrod');
  await expect(preview).toContainText('Skip `macrod service-unit install`');

  // Switching to Windows resets Nix to the PowerShell installer.
  await section.locator('label', { hasText: 'Windows' }).click();
  await expect(preview).toContainText(
    'https://releases.macro.com/macrod/install.ps1'
  );
  await expect(section.getByRole('radio', { name: 'Nix' })).toBeDisabled();

  // Adding custom instructions updates the prompt and copies the exact text.
  await section
    .getByLabel('Custom instructions (optional)')
    .fill('Use ~/work as workspace');
  await expect(preview).toContainText('Additional instructions:');
  await expect(preview).toContainText('Use ~/work as workspace');

  await section.getByRole('button', { name: 'Expand' }).click();
  await expect(
    section.getByRole('button', { name: 'Collapse' })
  ).toHaveAttribute('aria-expanded', 'true');

  await section.getByRole('button', { name: 'Copy prompt' }).click();
  await expect(section.locator('[data-copy-feedback=""]')).toBeVisible();
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toContain('https://releases.macro.com/macrod/install.ps1');
  expect(copied).toContain('Use ~/work as workspace');
});

test('keeps the copy-prompt card free of horizontal overflow on narrow mobile screens', async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 375, height: 812 },
    isMobile: true,
    hasTouch: true,
    reducedMotion: 'reduce',
  });
  const page = await context.newPage();
  try {
    await page.goto('/tests/ui/local-runtime/index.html?view=install');

    const section = page.getByRole('region', {
      name: 'Set up with your agent',
    });
    await expect(section).toBeVisible();

    const metrics = await page.evaluate(() => {
      const settings = document.querySelector('[data-settings-page]');
      return {
        coarsePointer: window.matchMedia('(pointer: coarse)').matches,
        touchAttr: document.documentElement.dataset.touchDevice,
        docOverflow:
          document.documentElement.scrollWidth -
          document.documentElement.clientWidth,
        settingsOverflow: settings
          ? settings.scrollWidth - settings.clientWidth
          : 0,
      };
    });
    expect(metrics.coarsePointer).toBe(true);
    expect(metrics.touchAttr).toBe('true');
    expect(metrics.docOverflow).toBeLessThanOrEqual(0);
    expect(metrics.settingsOverflow).toBeLessThanOrEqual(0);
  } finally {
    await context.close();
  }
});
