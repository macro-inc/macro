import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const SECRET = 'fixture-secret-never-in-the-row';
const SHOTS = process.env.AGENT_REQUESTS_SCREENSHOT_DIR;

function row(page: Page) {
  return page.locator('[data-agent-request]');
}

async function rowHeight(page: Page) {
  const box = await row(page).boundingBox();
  if (!box) throw new Error('The request row is not rendered');
  return box.height;
}

async function open(page: Page, query: string) {
  await page.goto(`/request-card.html?${query}`);
  await expect(row(page)).toBeVisible();
}

/** "Add new" is on the card on desktop, in the card's sheet on touch. */
async function addNew(page: Page, isMobile: boolean) {
  if (isMobile) {
    await row(page)
      .getByRole('button', { name: 'More ways to answer' })
      .click();
    await page.getByRole('button', { name: 'Add new' }).click();
  } else {
    await row(page).getByRole('button', { name: 'Add new' }).click();
  }
  await expect(
    page.getByRole('button', { name: 'Save and share' })
  ).toBeVisible();
}

// The channel list measures a row once when it mounts, so no state may change
// its height.
test('the row keeps one height in every state', async ({ page }) => {
  await open(page, 'scenario=owner');
  const height = await rowHeight(page);
  for (const scenario of [
    'member',
    'answered',
    'review',
    'declined',
    'expired',
  ]) {
    await open(page, `scenario=${scenario}`);
    expect(await rowHeight(page), scenario).toBe(height);
  }
});

test('the owner picks a matching vault item and it is shared', async ({
  page,
}) => {
  await open(page, 'scenario=owner');
  const height = await rowHeight(page);
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();

  const picker = page.getByRole('dialog');
  await expect(
    picker.getByText('GitHub deploy account', { exact: true })
  ).toBeVisible();
  await expect(picker.getByText('Gist bot', { exact: true })).toBeVisible();
  await expect(picker.getByText('GitLab', { exact: true })).toHaveCount(0);
  await expect(picker.getByText('Company card', { exact: true })).toHaveCount(
    0
  );
  await expect(
    picker.getByText('GitHub API token', { exact: true })
  ).toHaveCount(0);
  // Each row says who added it and whether picking it shares it at once.
  await expect(
    picker.getByRole('button', { name: /GitHub deploy account/ })
  ).toContainText('Added by Dana Whitfield');
  await expect(
    picker.getByRole('button', { name: /GitHub deploy account/ })
  ).toContainText('Shares now');
  await expect(picker.getByRole('button', { name: /Gist bot/ })).toContainText(
    'Added by Sam Ortiz'
  );
  await expect(picker.getByRole('button', { name: /Gist bot/ })).toContainText(
    'Needs review'
  );
  await picker.getByRole('button', { name: 'Show other sites' }).click();
  await expect(picker.getByText('GitLab', { exact: true })).toBeVisible();
  await expect(picker.getByText('Company card', { exact: true })).toHaveCount(
    0
  );

  await picker.getByText('GitHub deploy account', { exact: true }).click();
  await expect(picker).toHaveCount(0);
  expect(await page.evaluate(() => window.calls.answers)).toEqual([
    { requestId: 'request-1', itemId: 'github-deploy' },
  ]);
  await expect(row(page)).toContainText(
    'Shared GitHub deploy account · by Dana Whitfield'
  );
  await expect(row(page).getByRole('button')).toHaveCount(0);
  expect(await rowHeight(page)).toBe(height);
});

test('the picker reads the kind ranked by the site, then by what is typed', async ({
  page,
}) => {
  await open(page, 'scenario=owner');
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();
  const picker = page.getByRole('dialog');
  await expect(picker.getByText('GitLab', { exact: true })).toHaveCount(0);
  expect(await page.evaluate(() => window.calls.pickerQueries.at(-1))).toEqual({
    kind: 'login',
    agentId: 'macro|research-agent@example.com',
    search: 'github.com',
  });

  // A search looks across every site.
  await picker
    .getByRole('searchbox', { name: 'Search your vault' })
    .fill('lab');
  await expect(picker.getByText('GitLab', { exact: true })).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => window.calls.pickerQueries.at(-1)?.search))
    .toBe('lab');
});

test('a full page of the site still offers other sites, listed by name', async ({
  page,
}) => {
  await open(page, 'scenario=owner&crowded');
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();
  const picker = page.getByRole('dialog');
  await expect(picker.getByText('GitLab', { exact: true })).toHaveCount(0);
  await expect(
    picker.getByText('Not every item is listed.', { exact: false })
  ).toBeVisible();
  await picker.getByRole('button', { name: 'Show other sites' }).click();
  await expect(picker.getByText('GitLab', { exact: true })).toBeVisible();
  expect(
    await page.evaluate(() => window.calls.pickerQueries.at(-1)?.search)
  ).toBe('');
});

test('an item the owner cannot manage goes to its reviewers', async ({
  page,
}) => {
  await open(page, 'scenario=owner&answer=review');
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();
  await page.getByRole('dialog').getByText('Gist bot', { exact: true }).click();
  await expect(row(page)).toContainText(
    'Sent to the item’s reviewers for approval'
  );
});

test('a refused answer keeps the card answerable and says why', async ({
  page,
}) => {
  await open(page, 'scenario=owner&answer=forbidden');
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();
  await page.getByRole('dialog').getByText('Gist bot', { exact: true }).click();
  await expect
    .poll(() => page.evaluate(() => window.calls.failures))
    .toEqual(['You can’t answer this request']);
  await page.keyboard.press('Escape');
  await expect(
    row(page).getByRole('button', { name: 'Choose from vault' })
  ).toBeEnabled();
});

test('a member sees the request read-only, waiting for the owner', async ({
  page,
}) => {
  await open(page, 'scenario=member');
  await expect(row(page)).toContainText('Waiting for Dana Whitfield');
  await expect(row(page).getByRole('button')).toHaveCount(0);
  await expect(row(page).locator('blockquote')).toHaveText(
    'I need to sign in to open the deploy dashboard and check why last night’s release failed.'
  );
});

test('a new login is saved to the vault, then shared, and its value stays out of the row', async ({
  page,
  isMobile,
}) => {
  await open(page, 'scenario=owner');
  await addNew(page, isMobile);
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue(
    'github.com'
  );
  await expect(page.getByLabel('Website')).toHaveValue('https://github.com');
  await page.getByLabel('Username').fill('deploy-bot');
  await page.getByLabel('Password', { exact: true }).fill(SECRET);
  await page.getByRole('button', { name: 'Save and share' }).click();

  await expect(row(page)).toContainText(
    'Shared github.com · by Dana Whitfield'
  );
  const calls = await page.evaluate(() => window.calls);
  expect(calls.created).toHaveLength(1);
  expect(calls.created[0]).toMatchObject({ kind: 'login', name: 'github.com' });
  expect(calls.answers).toEqual([
    {
      requestId: 'request-1',
      itemId: `created-${calls.created[0]?.operationId}`,
    },
  ]);
  expect(JSON.stringify(calls)).not.toContain(SECRET);
  expect(
    await row(page).evaluate((element) => element.outerHTML)
  ).not.toContain(SECRET);
});

test('a card is added as a card item, with no copy controls', async ({
  page,
  isMobile,
}) => {
  await open(page, 'scenario=owner&need=card');
  await expect(row(page)).toContainText('Needs a card for shop.example.com');
  await addNew(page, isMobile);
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue(
    'shop.example.com'
  );
  await expect(page.getByLabel('Card number')).toBeVisible();
  await expect(page.getByRole('button', { name: /copy/i })).toHaveCount(0);
  await page.getByLabel('Card number').fill(SECRET);
  await page.getByRole('button', { name: 'Save and share' }).click();
  await expect(row(page)).toContainText('Shared shop.example.com');
  expect(await page.evaluate(() => window.calls.created[0]?.kind)).toBe('card');
  expect(
    await row(page).evaluate((element) => element.outerHTML)
  ).not.toContain(SECRET);
});

test('the card picker offers cards only', async ({ page }) => {
  await open(page, 'scenario=owner&need=card');
  await row(page).getByRole('button', { name: 'Choose from vault' }).click();
  const picker = page.getByRole('dialog');
  await expect(picker.getByText('Company card', { exact: true })).toBeVisible();
  await expect(picker.getByText('Travel card', { exact: true })).toBeVisible();
  await expect(
    picker.getByText('GitHub deploy account', { exact: true })
  ).toHaveCount(0);
  await expect(picker.getByRole('button', { name: /copy/i })).toHaveCount(0);
});

test('an open request past its time reads as expired, with no answers', async ({
  page,
}) => {
  await open(page, 'scenario=expired');
  await expect(row(page)).toContainText('Expired · ask again');
  await expect(row(page).getByRole('button')).toHaveCount(0);
});

test('the owner can decline', async ({ page, isMobile }) => {
  await open(page, 'scenario=owner');
  if (isMobile) {
    await row(page)
      .getByRole('button', { name: 'More ways to answer' })
      .click();
    await page.getByRole('button', { name: 'Decline' }).click();
  } else {
    await row(page).getByRole('button', { name: 'Decline' }).click();
  }
  await expect(row(page)).toContainText('Declined by Dana Whitfield');
  expect(await page.evaluate(() => window.calls.declines)).toEqual([
    'request-1',
  ]);
});

test('an approval keeps one height in every state, screenshot room reserved', async ({
  page,
}) => {
  await open(page, 'kind=approval&scenario=owner');
  const height = await rowHeight(page);
  for (const scenario of ['member', 'approved', 'declined', 'expired']) {
    await open(page, `kind=approval&scenario=${scenario}`);
    expect(await rowHeight(page), scenario).toBe(height);
  }
  // The frame's height comes from the request, not from the image.
  const frame = row(page).locator('[data-approval-screenshot]');
  expect((await frame.boundingBox())?.height).toBeCloseTo(160, 0);
  // Without a screenshot the card is shorter, and stays one height too.
  await open(page, 'kind=approval&scenario=owner&screenshot=none');
  const bare = await rowHeight(page);
  expect(bare).toBeCloseTo(height - 160 - 8, 0);
  await open(page, 'kind=approval&scenario=approved&screenshot=none');
  expect(await rowHeight(page)).toBe(bare);
});

test('someone the agent asked approves, and the card says who', async ({
  page,
}) => {
  await open(page, 'kind=approval&scenario=owner');
  await expect(row(page)).toContainText('Asks for your approval');
  await expect(row(page).locator('[data-approval-danger]')).toHaveText(
    'Payment'
  );
  await expect(row(page).locator('blockquote')).toHaveText(
    'The domain renewal is in the cart at $120 for a year. Pay with the company card now?'
  );
  await expect(
    row(page).getByRole('img', { name: 'What the agent is about to do' })
  ).toBeVisible();
  const height = await rowHeight(page);
  await row(page).getByRole('button', { name: 'Approve' }).click();
  await expect(row(page)).toContainText('Approved by Dana Whitfield');
  expect(await page.evaluate(() => window.calls.approvals)).toEqual([
    'approval-1',
  ]);
  await expect(row(page).getByRole('button')).toHaveCount(0);
  expect(await rowHeight(page)).toBe(height);
});

test('an approval can be declined', async ({ page }) => {
  await open(page, 'kind=approval&scenario=owner');
  await row(page).getByRole('button', { name: 'Decline' }).click();
  await expect(row(page)).toContainText('Declined by Dana Whitfield');
  expect(await page.evaluate(() => window.calls.approvalDeclines)).toEqual([
    'approval-1',
  ]);
});

test('a refused approval keeps the card answerable and says why', async ({
  page,
}) => {
  await open(page, 'kind=approval&scenario=owner&answer=forbidden');
  await row(page).getByRole('button', { name: 'Approve' }).click();
  await expect
    .poll(() => page.evaluate(() => window.calls.failures))
    .toEqual(['Only the people the agent asked can answer']);
  await expect(
    row(page).getByRole('button', { name: 'Approve' })
  ).toBeEnabled();
});

test('someone the agent did not ask sees the approval read-only', async ({
  page,
}) => {
  await open(page, 'kind=approval&scenario=member');
  await expect(row(page)).toContainText('Waiting for Dana Whitfield');
  await expect(row(page).getByRole('button')).toHaveCount(0);
});

// Screenshots of every state in both themes, for review.
test('screenshots', async ({ page, isMobile }, info) => {
  test.skip(!SHOTS, 'AGENT_REQUESTS_SCREENSHOT_DIR is not set');
  // Every state in two themes takes longer than one test's default.
  test.setTimeout(120_000);
  const directory = SHOTS ?? '';
  mkdirSync(directory, { recursive: true });
  const shot = async (theme: string, name: string) => {
    // Let entrances (the card's fade-in, a sheet sliding up) finish first.
    await page.evaluate(() =>
      Promise.all(
        document
          .getAnimations()
          .filter(
            (animation) =>
              animation.effect?.getComputedTiming().iterations !== Infinity
          )
          .map((animation) => animation.finished.catch(() => undefined))
      )
    );
    // A drawer slides by a transform it sets frame by frame: wait until it
    // has not moved for twenty frames.
    await page.waitForFunction(
      () =>
        new Promise<boolean>((resolve) => {
          const sheet = document.querySelector('[role="dialog"]');
          if (!sheet) return resolve(true);
          const top = sheet.getBoundingClientRect().top;
          let frames = 0;
          const check = () => {
            if (sheet.getBoundingClientRect().top !== top)
              return resolve(false);
            if (++frames === 20) return resolve(true);
            requestAnimationFrame(check);
          };
          requestAnimationFrame(check);
        })
    );
    await page.screenshot({
      path: join(directory, `${info.project.name}-${theme}-${name}.png`),
    });
  };
  for (const theme of ['light', 'dark']) {
    for (const scenario of [
      'owner',
      'member',
      'answered',
      'review',
      'declined',
      'expired',
    ]) {
      await open(page, `theme=${theme}&scenario=${scenario}`);
      await shot(theme, scenario);
    }
    await open(page, `theme=${theme}&scenario=owner&need=card`);
    await shot(theme, 'owner-card');

    for (const scenario of ['owner', 'member', 'approved', 'declined']) {
      await open(page, `theme=${theme}&kind=approval&scenario=${scenario}`);
      await expect(
        row(page).getByRole('img', { name: 'What the agent is about to do' })
      ).toBeVisible();
      await shot(theme, `approval-${scenario}`);
    }
    await open(
      page,
      `theme=${theme}&kind=approval&scenario=owner&screenshot=none`
    );
    await shot(theme, 'approval-no-screenshot');

    await open(page, `theme=${theme}&scenario=owner`);
    await row(page).getByRole('button', { name: 'Choose from vault' }).click();
    await expect(
      page.getByText('GitHub deploy account', { exact: true })
    ).toBeVisible();
    await shot(theme, 'picker');

    if (isMobile) {
      await open(page, `theme=${theme}&scenario=owner`);
      await row(page)
        .getByRole('button', { name: 'More ways to answer' })
        .click();
      await expect(page.getByRole('button', { name: 'Decline' })).toBeVisible();
      await shot(theme, 'more-sheet');
    }

    await open(page, `theme=${theme}&scenario=owner`);
    await addNew(page, isMobile);
    await shot(theme, 'form-login');

    await open(page, `theme=${theme}&scenario=owner&need=card`);
    await addNew(page, isMobile);
    await shot(theme, 'form-card');

    await open(page, `theme=${theme}&scenario=owner&answer=review`);
    await row(page).getByRole('button', { name: 'Choose from vault' }).click();
    await page
      .getByRole('dialog')
      .getByText('Gist bot', { exact: true })
      .click();
    await expect(row(page)).toContainText('Sent to');
    await shot(theme, 'sent-for-approval');
  }
});
