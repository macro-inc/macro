import { expect, type Page, type Route, test } from '@playwright/test';

const TASK_ID = '0198a1b2-c3d4-7e5f-8061-728394a5b6c7';
const ADDRESS = 'new@example.com';
const OUTSIDER = 'macro|freelancer@example.com';
const NO_ACCOUNT = `${ADDRESS} isn’t on Macro yet. Share with them to invite them.`;
const isTaskDetails = (url: URL) =>
  url.pathname.endsWith(`/documents/${TASK_ID}`);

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
    if (url.pathname.endsWith('/graphql')) {
      const { variables } = route.request().postDataJSON();
      const id = variables?.initiativeId;
      if (id)
        return json({
          data: {
            user: {
              id: 'macro|ada@example.com',
              visibleInitiative: {
                __typename: 'GraphqlSoupInitiative',
                id,
                displayName: id.endsWith('d1')
                  ? 'Alpha project'
                  : 'Beta project',
                appearance: null,
                metadata: { ownerId: 'macro|ada@example.com' },
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'OWNER',
                },
              },
            },
          },
        });
    }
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
    if (isTaskDetails(url))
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

test.beforeEach(async ({ page }, info) => {
  await scriptServices(page);
  const filters = info.tags.includes('@project-filter');
  await page.goto(
    '/src/features/property/browser-test/outside-assignee.html' +
      (filters ? '?project-filter' : '')
  );
  await expect(
    filters
      ? page.getByRole('region', { name: 'List project', exact: true })
      : page.getByRole('button', { name: 'Assignees', exact: true })
  ).toBeVisible({ timeout: 60_000 });
});

async function inviteTypedAddress(page: Page, choose: 'click' | 'Enter') {
  await expect(page.getByLabel('Add assignees...')).toBeFocused();
  await page.keyboard.type(ADDRESS);
  const invite = page.getByText(`Invite ${ADDRESS}`, { exact: true });
  if (choose === 'click') return invite.click();
  await expect(invite).toBeVisible();
  await page.keyboard.press('Enter');
}

async function openCardPicker(page: Page) {
  await page.getByText('Task preview').hover();
  await page.getByRole('button', { name: 'Card assignees' }).click();
}

test('an address with no account opens Share with it, and closing Share returns to the pill', async ({
  page,
}) => {
  const pill = page.getByRole('button', { name: 'Assignees', exact: true });
  const share = page.getByRole('dialog', { name: 'Share: [fixture] Task' });
  // The second invite finds Share and the task's details loaded, so Share
  // opens before the picker has handed focus back to the pill.
  for (const invite of ['first invite', 'second invite']) {
    await test.step(invite, async () => {
      await pill.click();
      await inviteTypedAddress(page, 'click');
      await expect(share.getByRole('link', { name: ADDRESS })).toBeVisible();

      await share.getByRole('button', { name: 'Cancel' }).click();
      await expect(share).toBeHidden();
      await expect(pill).toBeFocused();
    });
  }
});

test('a task whose details can’t load ends the invite with a toast, and a later invite opens Share', async ({
  page,
}) => {
  // Not a server error: the storage client retries those for half a minute.
  const fail = (route: Route) => route.fulfill({ status: 404, body: '' });
  await page.route(isTaskDetails, fail);
  await openCardPicker(page);
  await inviteTypedAddress(page, 'click');

  await expect(
    page.getByText(`Couldn’t open Share to invite ${ADDRESS}`)
  ).toBeVisible({ timeout: 10_000 });
  // The card stays open while an invite runs; once it is over, moving away
  // closes the card.
  await page.mouse.move(0, 0);
  await expect(page.getByText('Card assignees')).toBeHidden();
  await expect(page.getByRole('dialog')).toHaveCount(0);

  await page.unroute(isTaskDetails, fail);
  await openCardPicker(page);
  await inviteTypedAddress(page, 'click');
  await expect(
    page
      .getByRole('dialog', { name: 'Share: [fixture] Task' })
      .getByRole('link', { name: ADDRESS })
  ).toBeVisible();
});

test('inside a hover card the invite opens Share on its own, which stays as the card closes', async ({
  page,
}) => {
  // Choosing Invite from the keyboard leaves the pointer on the card, so
  // only the invite can close it.
  await openCardPicker(page);
  await inviteTypedAddress(page, 'Enter');

  const share = page.getByRole('dialog', { name: 'Share: [fixture] Task' });
  await expect(share.getByRole('link', { name: ADDRESS })).toBeVisible();
  // Share hides the rest of the page from role queries, so look for the
  // card's text itself.
  await expect(page.getByText('Card assignees')).toBeHidden();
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

  await expect(editor.getByText(NO_ACCOUNT)).toBeVisible();
  await expect(editor.getByRole('option')).toHaveCount(0);
});

test('the bulk editor says the typed address has no account above Clear all, which Enter leaves alone until chosen', async ({
  page,
}) => {
  const editor = page.getByRole('region', {
    name: 'Assigned task',
    exact: true,
  });
  const search = editor.getByLabel('Search assignees');
  const saved = editor.getByTestId('saved-assignees');
  await search.fill(ADDRESS);

  await expect(editor.locator('[role="status"], [role="option"]')).toHaveText([
    NO_ACCOUNT,
    'Clear all assignees',
  ]);
  await search.press('Enter');
  await expect(saved).toHaveText('Nothing saved');

  await search.press('ArrowDown');
  await search.press('Enter');
  await expect(saved).toHaveText('');
});

test('an outside suggestion stays selected and returns from device recents after reload', async ({
  page,
}) => {
  const viewer = 'macro|ada@example.com';
  const teammate = 'macro|teammate@example.com';
  const teamId = '0198a1b2-c3d4-7e5f-8061-728394a5b6c8';
  await page.route('**/auth/team', (route) =>
    route.fulfill({
      json: {
        team: {
          id: teamId,
          name: 'Fixture team',
          slug: 'fixture-team',
          owner_id: viewer,
          allow_non_admin_invites: true,
          crm_enabled: true,
          enterprise: false,
        },
        members: [viewer, teammate].map((user_id) => ({
          user_id,
          team_id: teamId,
          role: 'owner',
          plan: 'premium',
        })),
        crm_member_access: {},
      },
    })
  );
  let suggested = true;
  await page.route('**/outside_team_people', (route) =>
    route.fulfill({ json: { user_ids: suggested ? [OUTSIDER] : [] } })
  );
  await page.reload();

  const pill = page.getByRole('button', { name: 'Assignees', exact: true });
  await pill.click();
  const menu = page.getByRole('menu');
  const heading = menu.getByText('Outside your team', { exact: true });
  const outsider = menu.locator('[data-entity-index]').filter({
    has: page.getByText('freelancer@example.com', { exact: true }),
  });
  await expect(heading).toBeVisible();
  await expect(outsider).toBeVisible();
  await expect(menu.locator('[data-entity-index]')).toContainText([
    'teammate@example.com',
    'freelancer@example.com',
    'Macro',
  ]);
  await outsider.click();
  await expect(outsider.getByRole('checkbox')).toBeChecked();
  await page.keyboard.press('Escape');

  // With no server suggestion and no saved property update, only this
  // viewer's persisted recent pick can offer the outsider on the next load.
  suggested = false;
  await page.reload();
  await pill.click();
  await expect(heading).toBeVisible();
  await expect(outsider).toBeVisible();
  await expect(outsider.getByRole('checkbox')).not.toBeChecked();
});

test.describe('property hover filtering', { tag: '@project-filter' }, () => {
  for (const surface of ['List project', 'Board project']) {
    test(`${surface} filters by the chosen project and omits actions when empty`, async ({
      page,
    }) => {
      const chip = page.getByRole('region', { name: surface, exact: true });
      await chip.locator('[data-slot="property-pill"]').hover();
      const action = page.getByRole('button', {
        name: 'Filter by Beta project',
        exact: true,
      });
      await expect(action).toBeVisible({ timeout: 10_000 });
      await action.click();
      await expect(page.getByTestId('filtered-project')).toHaveText(
        '0198a1b2-c3d4-7e5f-8061-728394a5b6d2'
      );
      await expect(page.getByRole('menu')).toHaveCount(0);
      await page.mouse.move(0, 0);
      await expect(action).toBeHidden();
      await page
        .getByRole('button', { name: 'Clear fixture projects' })
        .click();
      await chip.locator('[data-slot="property-pill"]').hover();
      await expect(
        page.getByText('No Project set', { exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: /^Filter by/ })
      ).toHaveCount(0);
    });
  }

  test('project hover filtering stays absent without a filter host', async ({
    page,
  }) => {
    await page
      .getByRole('region', { name: 'Project without filter host' })
      .locator('[data-slot="property-pill"]')
      .hover();
    await expect(page.getByText('Beta project', { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: /^Filter by/ })).toHaveCount(
      0
    );
  });

  test('the shared hover action still filters by an assignee', async ({
    page,
  }) => {
    await page
      .getByRole('region', { name: 'List assignee' })
      .locator('[data-slot="property-pill"]')
      .hover();
    const action = page.getByRole('button', { name: /^Filter by/ });
    await expect(action).toBeVisible();
    await action.click();
    await expect(page.getByTestId('filtered-project')).toHaveText(
      'macro|ada@example.com'
    );
  });

  test.describe('touch hover actions', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });
    test('neither project nor assignee chips expose hover actions on a phone', async ({
      page,
    }) => {
      for (const name of ['List project', 'Board project', 'List assignee']) {
        const chip = page
          .getByRole('region', { name, exact: true })
          .locator('[data-slot="property-pill"]');
        await chip.tap({ force: true });
        await expect(
          page.getByRole('button', { name: /^Filter by/ })
        ).toHaveCount(0);
      }
      await expect(page.getByTestId('filtered-project')).toBeEmpty();
    });
  });
});
