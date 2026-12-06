import { expect, type Locator, type Page, test } from '@playwright/test';
import {
  addedOptionData,
  BLOCKED,
  definitionsData,
  ensureTagSetData,
  entityPropertiesData,
  FOLLOW_UP,
  optionsData,
  tagPropertiesData,
  tagSetsData,
  URGENT,
} from './submenu-data';

/** A request the test lets through when it chooses. */
function gate() {
  let open = () => {};
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { open, opened };
}

type TagWrite = { addOptionIds: string[]; removeOptionIds: string[] };

type Body = {
  operationName?: string;
  variables?: {
    input?: { properties?: TagWrite[] };
    scope?: unknown;
    propertyDefinitionId?: unknown;
  };
};

/**
 * Answers the fixture's requests. The document carries `applied` tags. The
 * current team, whose first read is what keeps the picker loading, waits for
 * `team`; the add a new tag starts with (EnsureTagSet) waits for `ensure`.
 * Tag writes and tag adds are recorded.
 */
async function backend(page: Page, applied: string[]) {
  const team = gate();
  const teamAsked = gate();
  const ensure = gate();
  const ensureAsked = gate();
  const wrote = gate();
  const writes: TagWrite[] = [];
  const adds: string[] = [];
  const errors: string[] = [];
  // Operations the fixture has no answer for; each gets `data: null`.
  const unanswered: string[] = [];
  // Every request stays on the dev server, which the routes below answer.
  const outside: string[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (url.protocol.startsWith('http') && url.hostname !== 'localhost')
      outside.push(request.url());
  });
  page.on('pageerror', (error) => errors.push(error.message));
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  // Serve the module graph through Playwright's request context: Chromium
  // otherwise cancels local module loads when host interfaces change.
  await page.route(/^http:\/\/localhost:\d+\//, async (route) => {
    await route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
  });
  await page.route('**/__macro_dev/**', async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/auth/team')) {
      teamAsked.open();
      await team.opened;
      await route.fulfill({ status: 404, json: {} });
      return;
    }
    if (path.endsWith('/auth/jwt/refresh')) {
      await route.fulfill({ json: {} });
      return;
    }
    if (!path.endsWith('/items/soup/graphql')) {
      await route.fulfill({ status: 404, json: {} });
      return;
    }
    const body: Body = request.postDataJSON();
    const data = await answer(body);
    await route.fulfill({ json: { data } });
  });

  async function answer(body: Body) {
    switch (body.operationName) {
      case 'PropertyCatalogDefinitions':
        return definitionsData(body.variables?.scope, false);
      case 'PropertyCatalogDefinitionsWithOptions':
        return definitionsData(body.variables?.scope, true);
      case 'PropertyCatalogOptions':
        return optionsData(body.variables?.propertyDefinitionId);
      case 'PropertyCatalogTagSets':
        return tagSetsData();
      case 'EntityProperties':
        return entityPropertiesData(applied);
      case 'EnsureTagSet':
        ensureAsked.open();
        await ensure.opened;
        return ensureTagSetData();
      case 'AddPropertyOption':
        adds.push(body.operationName);
        return addedOptionData();
      case 'UpdateEntityPropertyOptions': {
        const write = body.variables?.input?.properties?.[0];
        const added = write?.addOptionIds ?? [];
        const removed = write?.removeOptionIds ?? [];
        writes.push({ addOptionIds: added, removeOptionIds: removed });
        wrote.open();
        const next = applied
          .filter((id) => !removed.includes(id))
          .concat(added);
        return { updateEntityPropertyOptions: tagPropertiesData(next) };
      }
      default:
        unanswered.push(body.operationName ?? 'unnamed');
        return null;
    }
  }

  // Signed in: catalog writes check the login before they are sent.
  await page.addInitScript(() => localStorage.setItem('macro:login', 'true'));
  await page.goto('/src/features/property/tags/browser-test/submenu.html');
  await expect(
    page.getByRole('heading', { name: 'Plan the offsite' })
  ).toBeVisible({ timeout: 60_000 });
  return {
    team,
    teamAsked,
    ensure,
    ensureAsked,
    wrote,
    writes,
    adds,
    errors,
    unanswered,
    outside,
  };
}

/** Opens File actions with the keyboard, which focuses Add tag. */
async function openFileActions(page: Page) {
  await page.getByRole('button', { name: 'File actions' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Add tag' })).toBeFocused();
}

/** Opens File actions and moves into Add tag with the keyboard. */
async function openAddTag(page: Page) {
  await openFileActions(page);
  await page.keyboard.press('ArrowRight');
}

/** Waits for the picker's search to take focus, as it does once shown. */
async function searchFocused(page: Page) {
  await expect(
    page.getByRole('textbox', { name: 'Change or add tags' })
  ).toBeFocused();
}

/** Where `menu` rests once its opening animation has finished. */
async function restingBox(menu: Locator) {
  await menu.evaluate((element) =>
    Promise.all(
      element
        .getAnimations({ subtree: true })
        .map((animation) => animation.finished)
    )
  );
  return menu.boundingBox();
}

test('Add tag loads its picker in the submenu, leaving the view and the menu in place', async ({
  page,
}) => {
  const stub = await backend(page, [URGENT]);
  await openFileActions(page);
  const menu = page.getByRole('menu', { name: 'File actions' });
  const before = await restingBox(menu);
  await page.keyboard.press('ArrowRight');
  await stub.teamAsked.opened;

  const loading = page.getByRole('status', { name: 'Loading tags' });
  await expect(loading).toBeVisible();
  await expect(page.getByText('The view is loading')).toHaveCount(0);
  await expect(page.locator('h1')).toHaveText('Plan the offsite');
  expect(await restingBox(menu)).toEqual(before);
  // The picker, its search focused, replaces the skeleton inside this same
  // submenu element.
  const submenu = await page
    .getByRole('menu', { name: 'Add tag' })
    .elementHandle();

  stub.team.open();
  await expect(page.getByRole('checkbox', { name: 'Urgent' })).toBeChecked();
  await searchFocused(page);
  await expect(loading).toHaveCount(0);
  expect(
    await submenu?.evaluate(
      (element) =>
        element.isConnected && element.contains(document.activeElement)
    )
  ).toBe(true);
  await page.keyboard.type('Follow');
  await page.keyboard.press('Enter');
  await stub.wrote.opened;
  expect(stub.writes).toEqual([
    { addOptionIds: [FOLLOW_UP], removeOptionIds: [] },
  ]);
  expect(stub.errors).toEqual([]);
  expect(stub.unanswered).toEqual([]);
  expect(stub.outside).toEqual([]);
});

test("a picker closed while it loads leaves the item's tags alone", async ({
  page,
}) => {
  const stub = await backend(page, [URGENT]);
  await openAddTag(page);
  await stub.teamAsked.opened;
  await expect(
    page.getByRole('status', { name: 'Loading tags' })
  ).toBeVisible();
  // A click outside the menu closes it; the menu hides the page from the
  // accessibility tree meanwhile, so click by position.
  await page.mouse.click(600, 500);
  await expect(page.getByRole('menu')).toHaveCount(0);
  stub.team.open();

  // The next write is the one this picker makes; had closing the first
  // picker written its empty selection, that write would come first and
  // remove Urgent.
  await openAddTag(page);
  await expect(page.getByRole('checkbox', { name: 'Urgent' })).toBeChecked();
  await searchFocused(page);
  await page.keyboard.type('Follow');
  await page.keyboard.press('Enter');
  await stub.wrote.opened;
  expect(stub.writes).toEqual([
    { addOptionIds: [FOLLOW_UP], removeOptionIds: [] },
  ]);
  expect(stub.errors).toEqual([]);
  expect(stub.unanswered).toEqual([]);
  expect(stub.outside).toEqual([]);
});

test('a second Enter while a new tag is being added adds it once', async ({
  page,
}) => {
  const stub = await backend(page, [URGENT]);
  stub.team.open();
  await openAddTag(page);
  await expect(page.getByRole('checkbox', { name: 'Urgent' })).toBeChecked();
  await searchFocused(page);
  await page.keyboard.type('Blocked');
  // Enter picks the create row, then the color, then the scope.
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await stub.ensureAsked.opened;
  await page.keyboard.press('Enter');
  stub.ensure.open();

  await stub.wrote.opened;
  await expect(page.getByRole('menu', { name: 'Add tag' })).toHaveCount(0);
  expect(stub.writes).toEqual([
    { addOptionIds: [BLOCKED], removeOptionIds: [] },
  ]);
  expect(stub.adds).toEqual(['AddPropertyOption']);
  expect(stub.errors).toEqual([]);
  expect(stub.unanswered).toEqual([]);
  expect(stub.outside).toEqual([]);
});
