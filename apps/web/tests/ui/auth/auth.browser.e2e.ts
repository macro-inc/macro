import { expect, test } from '@playwright/test';
import {
  expectLanded,
  fakeAuth,
  fakeCalls,
  openFixture,
  signInWithCode,
} from './fixture-page';

test('an emailed code submits at ten digits after stripping separators', async ({
  page,
}) => {
  await openFixture(page, '/?page=login');
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'returning@example.com', '01234-56789');
  await expectLanded(page, '/');
});

test('a six-digit code can be submitted manually during the rollout', async ({
  page,
}) => {
  await openFixture(page, '/?page=login', { code: '424242' });
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'returning@example.com', '424242');
  expect(
    (await fakeCalls(page)).filter((call) => call.startsWith('verify:'))
  ).toEqual([]);
  await page.getByRole('button', { name: 'Verify', exact: true }).click();
  await expectLanded(page, '/');
});

test('email verification retries cleanup without reusing a consumed code', async ({
  page,
}) => {
  await openFixture(page, '/?page=login&cleanupFailure=once');
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'cleanup@example.com', '0123456789');
  await expect(
    page.getByRole('status', { name: 'Notifications' })
  ).toContainText('Local cleanup failed');
  const verify = page.getByRole('button', { name: 'Verify', exact: true });
  await expect(verify).toBeEnabled();
  await expect(page.getByLabel('One-time code')).toHaveValue('0123456789');
  await verify.click();
  await expect(
    page.getByRole('heading', { level: 1, name: 'Create your workspace' })
  ).toBeVisible();
  expect(
    (await fakeCalls(page)).filter((call) => call.startsWith('verify:'))
  ).toHaveLength(1);
});

test('changing the email after cleanup failure starts fresh verification', async ({
  page,
}) => {
  await openFixture(page, '/?page=login&cleanupFailure=once');
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'first@example.com', '0123456789');
  await expect(
    page.getByRole('status', { name: 'Notifications' })
  ).toContainText('Local cleanup failed');
  await page.getByRole('button', { name: 'Change email', exact: true }).click();
  await signInWithCode(page, 'second@example.com', '0123456789');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Create your workspace' })
  ).toBeVisible();
  expect(
    (await fakeCalls(page)).filter((call) => call.startsWith('verify:'))
  ).toEqual([
    'verify:first@example.com:0123456789',
    'verify:second@example.com:0123456789',
  ]);
  expect((await fakeAuth(page)).user?.email).toBe('second@example.com');
});

test('a wrong code can be corrected without starting over', async ({
  page,
}) => {
  await openFixture(page, '/?page=login&verifyLatency=300');
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'returning@example.com', '1111111111');
  await expect(page.getByRole('alert')).toHaveText('Invalid code.');
  const code = page.getByLabel('One-time code');
  await expect(code).toHaveValue('');
  await expect(code).toBeFocused();
  await expect(page.getByRole('button', { name: 'Verify' })).toBeDisabled();
  await page.keyboard.press('Enter');
  expect(
    (await fakeCalls(page)).filter((call) => call.startsWith('verify:'))
  ).toEqual(['verify:returning@example.com:1111111111']);
  await page.keyboard.type('0123456789');
  await expectLanded(page, '/');
});

test('a rate-limited code check says to wait instead of calling the code invalid', async ({
  page,
}) => {
  await openFixture(page, '/?page=login', {
    codeAttempts: { 'returning@example.com': 5 },
  });
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'returning@example.com', '0123456789');
  await expect(page.getByRole('alert')).toHaveText(
    'Too many attempts. Wait a minute, then try again.'
  );
  await expect(page.getByLabel('One-time code')).toHaveValue('0123456789');
  await expect(page.getByRole('button', { name: 'Verify' })).toBeEnabled();
});

test('Google sign-in comes back with a session code the page redeems', async ({
  page,
}) => {
  await openFixture(page, '/?page=login', {
    ssoEmail: 'returning@example.com',
  });
  await page.getByRole('button', { name: 'Continue with Google' }).click();
  await expectLanded(page, '/');
  const world = await fakeAuth(page);
  expect(Object.keys(world.sessionTokens)).toEqual([
    expect.stringMatching(/^google-/),
  ]);
  expect(world.user?.email).toBe('returning@example.com');
});

test('an expired session code leaves the visitor on sign-in', async ({
  page,
}) => {
  await openFixture(page, '/?page=login&token=expired');
  await expect(page.getByRole('status', { name: 'Notifications' })).toHaveText(
    'Sign-in failed. Please try again.'
  );
  await expect(
    page.getByRole('button', { name: 'Continue with Google' })
  ).toBeVisible();
});

test('a password account signs in with its password', async ({ page }) => {
  await openFixture(page, '/?page=login', {
    passwordAccounts: { 'demo@acme.com': 'hunter2' },
    accounts: { 'demo@acme.com': { tutorialComplete: true } },
  });
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await page.getByPlaceholder('you@company.com').fill('demo@acme.com');
  await page.getByRole('button', { name: 'Continue', exact: true }).click();
  await page.getByPlaceholder('Password').fill('hunter2');
  await page.getByRole('button', { name: 'Continue', exact: true }).click();
  await expectLanded(page, '/');
});

test('a new user who signs in by email continues into onboarding', async ({
  page,
}) => {
  await openFixture(page, '/?page=login');
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'fresh@example.com', '0123456789');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Create your workspace' })
  ).toBeVisible();
});

test('desktop sign-up: slides, Google, then onboarding resumes at the work inbox', async ({
  page,
}) => {
  await openFixture(page, '/?page=signup', { ssoEmail: 'founder@acme.com' });
  await page
    .locator('label')
    .filter({ has: page.getByRole('radio', { name: 'Lilac' }) })
    .click();
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue with Google' }).click();

  // Back from Google: signed in, onboarding picks up where sign-up left off.
  await expect(
    page.getByRole('heading', { level: 1, name: /Connect your work/ })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Connect work email' }).click();
  await expect(page.getByText('founder@acme.com')).toBeVisible();
  expect((await fakeAuth(page)).user).toMatchObject({
    email: 'founder@acme.com',
    tutorialComplete: false,
  });
  expect(
    await page.evaluate(
      () =>
        JSON.parse(sessionStorage.getItem('auth-fixture:onboarding') ?? '{}')
          .accent
    )
  ).toBe('#b8a1ed');
});

test('a returning visitor on sign-up can switch to sign in', async ({
  page,
}) => {
  await openFixture(page, '/?page=signup');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Create your workspace' })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Sign in instead' }).click();
  await expect(
    page.getByRole('heading', { level: 1, name: 'Welcome to Macro' })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Continue with email' }).click();
  await signInWithCode(page, 'returning@example.com', '0123456789');
  await expectLanded(page, '/');
});

test('returning from Google sign-up settles into onboarding without flashing', async ({
  page,
}) => {
  // Record, from the first paint of every load, whether the signed-out slide
  // ever shows, and whether the placeholder comes back after a real step.
  await page.addInitScript(() => {
    const w = window as unknown as {
      __frames: { signedOut: boolean; placeholderAfterStep: boolean };
    };
    w.__frames = { signedOut: false, placeholderAfterStep: false };
    let sawStep = false;
    const check = () => {
      const text = document.body?.textContent ?? '';
      if (text.includes('Your work email becomes your Macro sign-in'))
        w.__frames.signedOut = true;
      const placeholder = !!document.querySelector(
        '[aria-label="Loading setup"]'
      );
      if (sawStep && placeholder) w.__frames.placeholderAfterStep = true;
      if (document.querySelector('h1')?.textContent?.includes('Connect your'))
        sawStep = true;
    };
    new MutationObserver(check).observe(document, {
      childList: true,
      subtree: true,
      characterData: true,
    });
  });
  await openFixture(page, '/?page=signup&latency=500&sso=cookie', {
    ssoEmail: 'founder@acme.com',
  });
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue with Google' }).click();

  // Back from Google: the session takes 500ms to resolve on the fresh load.
  await expect(
    page.getByRole('heading', { level: 1, name: /Connect your work/ })
  ).toBeVisible();
  // Settled: the step's inbox lookup has landed.
  await expect(
    page.getByRole('button', { name: 'Connect work email' })
  ).toBeEnabled();
  expect(
    await page.evaluate(
      () =>
        (
          window as unknown as {
            __frames: { signedOut: boolean; placeholderAfterStep: boolean };
          }
        ).__frames
    )
  ).toEqual({ signedOut: false, placeholderAfterStep: false });
});

test('a failed provider sign-up falls back to the email form with the reason', async ({
  page,
}) => {
  await openFixture(page, '/?page=signup&sso_error=admin_consent_required', {
    ssoEmail: 'founder@example.com',
  });
  await expect(
    page.getByText(
      'Your organization needs an admin to approve Macro. Continue with your email instead.'
    )
  ).toBeVisible();
  await expect(page.getByPlaceholder(/you@company\.com/)).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Continue with Microsoft' })
  ).toHaveCount(0);
});

test('with Microsoft sign-up off, the work step is Google only as before', async ({
  page,
}) => {
  await openFixture(page, '/?page=signup&microsoft=off', {
    ssoEmail: 'founder@example.com',
  });
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(
    page.getByRole('heading', { level: 1, name: /Connect your work/ })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Connect work email' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Continue with Microsoft' })
  ).toHaveCount(0);
});

test('the Apple sign-in icon fits its viewport on a phone', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openFixture(page, '/?page=login&apple=true');
  const button = page.getByRole('button', { name: 'Continue with Apple' });
  await expect(button).toBeVisible();
  const icon = button.locator('svg');
  const bounds = await icon.evaluate((svg: SVGSVGElement) => {
    const viewport = svg.getBoundingClientRect();
    const paths = Array.from(svg.querySelectorAll('path')).map((path) => {
      const box = path.getBBox();
      const matrix = path.getScreenCTM();
      if (!matrix) throw new Error('Apple icon is not laid out');
      const start = new DOMPoint(box.x, box.y).matrixTransform(matrix);
      const end = new DOMPoint(
        box.x + box.width,
        box.y + box.height
      ).matrixTransform(matrix);
      return { left: start.x, top: start.y, right: end.x, bottom: end.y };
    });
    return {
      viewport: {
        left: viewport.left,
        top: viewport.top,
        right: viewport.right,
        bottom: viewport.bottom,
      },
      paths,
    };
  });
  await page.screenshot({ path: test.info().outputPath('apple-sign-in.png') });
  for (const path of bounds.paths) {
    expect(path.left).toBeGreaterThanOrEqual(bounds.viewport.left);
    expect(path.top).toBeGreaterThanOrEqual(bounds.viewport.top);
    expect(path.right).toBeLessThanOrEqual(bounds.viewport.right);
    expect(path.bottom).toBeLessThanOrEqual(bounds.viewport.bottom);
  }
});
