import { expect, type Page, type Request, test } from '@playwright/test';
import {
  definitionRecord,
  optionRecord,
} from '@queries/properties/catalog/fixture-routes';
import type { TeamWithMembers } from '@service-auth/generated/schemas/teamWithMembers';
import type {
  CreatePropertyDefinitionMutationVariables,
  PropertyCatalogDefinitionsWithOptionsQuery,
} from '@service-storage/graphql/generated/graphql';
import { CATALOG, definition, TEAM_ID, VIEWER_ID } from './add-property-data';

const TEAM: TeamWithMembers = {
  team: {
    id: TEAM_ID,
    name: 'Fixture team',
    slug: 'fixture-team',
    owner_id: VIEWER_ID,
    allow_non_admin_invites: true,
    crm_enabled: true,
    enterprise: false,
    prevent_completing_blocked_tasks: false,
  },
  members: [
    { user_id: VIEWER_ID, team_id: TEAM_ID, role: 'owner', plan: 'premium' },
  ],
  crm_member_access: {},
};

type CatalogDefinition =
  PropertyCatalogDefinitionsWithOptionsQuery['user']['propertyDefinitions'][number];

const addButton = (page: Page) =>
  page.getByRole('button', { name: 'Add property', exact: true });
const searchField = (page: Page) =>
  page.getByPlaceholder('Search or create a property…');
const popover = (page: Page) =>
  page.getByRole('dialog', { name: 'Add property', exact: true });
const propertyListbox = (page: Page) =>
  popover(page).getByRole('listbox', { name: 'Properties' });
const catalogRows = (page: Page) => propertyListbox(page).getByRole('option');
// The value editor hides the rest of the page from the accessibility tree.
const propertyChip = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true, includeHidden: true });
const isCreateRequest = (request: Request) =>
  request.url().endsWith('/items/soup/graphql') &&
  request.postDataJSON()?.operationName === 'CreatePropertyDefinition';

async function beginCreation(page: Page, name: string) {
  await expect(catalogRows(page).first()).toBeVisible();
  await expect(searchField(page)).toBeFocused();
  await page.keyboard.type(name);
  await expect(
    propertyListbox(page).getByRole('option', { name: `Create “${name}”` })
  ).toBeVisible();
  await page.keyboard.press('Enter');
  const nameField = page.getByRole('textbox', { name: 'Property name' });
  await expect(nameField).toBeFocused();
  await expect(nameField).toHaveValue(name);
}

test.beforeEach(async ({ page, baseURL }) => {
  const catalog: CatalogDefinition[] = CATALOG.map((item) => ({
    ...definitionRecord(item),
    options: [],
  }));

  // Follow the dev proxy's wire shapes and keep every request off the backend.
  const isService = (url: URL) =>
    url.origin !== baseURL || url.pathname.startsWith('/__macro_dev/');
  // Use Playwright's request context for Vite modules, as the tag fixtures do.
  // Chromium can cancel its own module loads when host interfaces change.
  await page.route(
    (url) => !isService(url),
    async (route) => {
      await route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
    }
  );
  await page.context().route(isService, async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.pathname.endsWith('/auth/team'))
      return route.fulfill({ json: TEAM });
    if (url.pathname.endsWith('/auth/jwt/refresh'))
      return route.fulfill({ json: {} });
    if (!url.pathname.endsWith('/items/soup/graphql'))
      return route.fulfill({ status: 404 });

    const { operationName, variables } = request.postDataJSON();
    switch (operationName) {
      case 'PropertyCatalogDefinitionsWithOptions':
        return route.fulfill({
          json: {
            data: { user: { id: VIEWER_ID, propertyDefinitions: catalog } },
          },
        });
      case 'PropertyCatalogOptions':
        return route.fulfill({
          json: {
            data: {
              user: {
                id: VIEWER_ID,
                propertyOptions:
                  catalog.find(
                    (item) => item.id === variables.propertyDefinitionId
                  )?.options ?? [],
              },
            },
          },
        });
      case 'CreatePropertyDefinition': {
        const { input }: CreatePropertyDefinitionMutationVariables = variables;
        const id = 'created-property';
        const created = definitionRecord({
          ...definition(
            id,
            input.displayName,
            input.dataType,
            input.scope === 'TEAM'
              ? { scope: 'team', team_id: TEAM_ID }
              : undefined
          ),
          is_multi_select: input.isMultiSelect ?? false,
        });
        const options = (input.options ?? []).map((option, index) =>
          optionRecord({
            id: `${id}-${index}`,
            propertyDefinitionId: id,
            displayOrder: option.displayOrder ?? index,
            value:
              option.value.number == null
                ? { type: 'string', value: option.value.string ?? '' }
                : { type: 'number', value: option.value.number },
          })
        );
        catalog.push({ ...created, options });
        return route.fulfill({
          json: { data: { createPropertyDefinition: created } },
        });
      }
      default:
        return route.fulfill({ status: 404 });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.addInitScript(() => localStorage.setItem('macro:login', 'true'));
  await page.goto('/src/features/property/browser-test/add-property.html');
  await expect(addButton(page)).toBeVisible({ timeout: 60_000 });
});

test.afterEach(async ({ page }) => {
  // Playwright can cancel outstanding Vite asset requests during teardown.
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('opens a focused search with available properties and their types', async ({
  page,
}) => {
  await expect(page.getByRole('button', { name: 'Subtitle' })).toBeVisible();
  await addButton(page).click();

  await expect(catalogRows(page)).toHaveText([
    /Review count\s*Number/,
    /Review summary\s*Text/,
    /Archived\s*Checkbox/,
  ]);
  await expect(
    popover(page).getByRole('option', { name: /Subtitle/ })
  ).toHaveCount(0);
  await expect(searchField(page)).toBeFocused();
});

test('picks a matching property, opens its editor, and remembers it for the next document', async ({
  page,
}) => {
  await addButton(page).click();
  await expect(catalogRows(page).first()).toContainText('Review count');
  await expect(searchField(page)).toBeFocused();
  await page.keyboard.type('review');
  await expect(catalogRows(page)).toHaveText([
    /Review count\s*Number/,
    /Review summary\s*Text/,
    /Create “review”/,
  ]);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');

  await expect(popover(page)).toBeHidden();
  const editor = page.getByRole('textbox', { name: 'Review summary' });
  await expect(propertyChip(page, 'Review summary')).toBeVisible();
  await expect(editor).toBeFocused();
  await page.keyboard.type('Discard this draft');
  await expect(editor).toHaveValue('Discard this draft');
  await page.keyboard.press('Escape');
  await expect(editor).toBeHidden();
  await expect(page.getByTestId('save-calls')).toHaveText('0');

  // The first document already has the property, so check recents on another.
  await page.getByRole('button', { name: 'Open second document' }).click();
  await addButton(page).click();
  await expect(catalogRows(page).first()).toContainText('Review summary');
});

test('Back and Escape preserve the search, then Escape restores trigger focus', async ({
  page,
}) => {
  await addButton(page).click();
  await beginCreation(page, 'Reading level');
  await page.getByRole('button', { name: 'Back' }).click();
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue('Reading level');

  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('textbox', { name: 'Property name' })
  ).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(searchField(page)).toBeFocused();
  await expect(searchField(page)).toHaveValue('Reading level');

  await page.keyboard.press('Escape');
  await expect(popover(page)).toBeHidden();
  await expect(addButton(page)).toBeFocused();
});

test('creates a team number property from the keyboard and focuses its value editor', async ({
  page,
}) => {
  // Without exit animations the form unmounts as its create lands.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.keyboard.press('Tab');
  await expect(addButton(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await beginCreation(page, 'Estimate');

  await page.keyboard.press('Tab');
  await expect(
    page.getByRole('radio', { name: 'Text', exact: true })
  ).toBeFocused();
  await page.keyboard.press('ArrowRight');
  const number = page.getByRole('radio', { name: 'Number', exact: true });
  await expect(number).toBeFocused();
  await expect(number).toBeChecked();
  await expect(
    page
      .getByRole('radiogroup', { name: 'Owner' })
      .getByText('Team', { exact: true })
  ).toBeVisible();
  const [request] = await Promise.all([
    page.waitForRequest(isCreateRequest, { timeout: 10_000 }),
    page.keyboard.press('ControlOrMeta+Enter'),
  ]);

  expect(request.postDataJSON().variables.input).toEqual({
    displayName: 'Estimate',
    dataType: 'NUMBER',
    scope: 'TEAM',
  });
  await expect(propertyChip(page, 'Estimate')).toBeVisible();
  const editor = page.getByRole('textbox', { name: 'Estimate' });
  await expect(editor).toBeFocused();
  await expect(editor).toHaveAttribute('inputmode', 'decimal');

  // A finished create leaves the next popover free to close.
  await page.keyboard.press('Escape');
  await addButton(page).click();
  await expect(searchField(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(popover(page)).toBeHidden();
});

test('goes back from options with Escape and creates an option property with both values', async ({
  page,
}) => {
  await addButton(page).click();
  await beginCreation(page, 'Stage');
  const type = page.getByRole('radio', { name: 'Option', exact: true });
  const draft = page.getByRole('textbox', { name: 'Add an option' });
  const next = page.getByRole('button', { name: 'Next' });

  await type.click();
  await next.click();
  await expect(draft).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(draft).toBeHidden();
  await expect(type).toBeChecked();

  await next.click();
  await expect(draft).toBeFocused();
  for (const option of ['Draft', 'Published']) {
    await page.keyboard.type(option);
    await page.keyboard.press('Enter');
  }
  await expect(
    page.getByRole('list', { name: 'Options' }).getByRole('listitem')
  ).toHaveText(['Draft', 'Published']);
  const [request] = await Promise.all([
    page.waitForRequest(isCreateRequest, { timeout: 10_000 }),
    popover(page)
      .getByRole('button', { name: /^Create\b/ })
      .click(),
  ]);

  expect(request.postDataJSON().variables.input).toMatchObject({
    displayName: 'Stage',
    dataType: 'SELECT_STRING',
    options: [
      { displayOrder: 0, value: { string: 'Draft' } },
      { displayOrder: 1, value: { string: 'Published' } },
    ],
  });
  await expect(propertyChip(page, 'Stage')).toBeVisible();
});

test('keeps keys typed straight after opening and after each step', async ({
  page,
}) => {
  await addButton(page).click();
  await page.keyboard.type('Stage');
  await expect(searchField(page)).toHaveValue('Stage');
  await page.keyboard.press('Enter');
  await expect(
    page.getByRole('textbox', { name: 'Property name' })
  ).toHaveValue('Stage');

  await page.getByRole('radio', { name: 'Option', exact: true }).click();
  await page.getByRole('button', { name: 'Next' }).click();
  await page.keyboard.type('Draft');
  await expect(
    page.getByRole('textbox', { name: 'Add an option' })
  ).toHaveValue('Draft');
});
