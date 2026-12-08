import { expect, type Page, test } from '@playwright/test';

function cell(page: Page) {
  return page.locator('[data-grid-row-id="record"] [data-grid-column="2"]');
}

test.describe('CRM contact mentions in database text', () => {
  const contactId = '10000000-0000-4000-8000-000000000001';
  const contactName = 'Sample Contact';

  test.beforeEach(async ({ context, page, baseURL }) => {
    await context.route('**/*', async (route) => {
      const request = route.request();
      const url = new URL(request.url());
      if (request.method() === 'POST') {
        if (url.pathname.endsWith('/items/soup/graphql')) {
          const body = request.postDataJSON();
          if (body.operationName === 'CrmContacts') {
            const search =
              body.variables?.input?.initial?.filters?.crmContactFilter?.and
                ?.right?.literal?.search ?? '';
            return route.fulfill({
              json: {
                data: {
                  user: {
                    id: 'fixture-viewer',
                    soup: {
                      items:
                        search === contactName
                          ? [
                              {
                                __typename: 'GraphqlSoupCrmContact',
                                id: contactId,
                                contactTeamId: 'fixture-team',
                                contactCompanyId: null,
                                contactCompanyName: null,
                                contactEmail: 'contact@example.invalid',
                                crmContactName: contactName,
                                hidden: false,
                                firstInteraction: null,
                                lastInteraction: null,
                                createdAt: '2026-01-01T00:00:00Z',
                                updatedAt: '2026-01-01T00:00:00Z',
                                viewedAt: null,
                              },
                            ]
                          : [],
                      nextCursor: null,
                    },
                  },
                },
              },
            });
          }
        }
        if (url.pathname.endsWith('/dss/search')) {
          return route.fulfill({ json: { results: [] } });
        }
      }
      if (
        url.origin === baseURL &&
        request.method() === 'GET' &&
        !url.pathname.startsWith('/__macro_dev/')
      ) {
        return route.continue();
      }
      return route.abort('blockedbyclient');
    });
    await context.routeWebSocket('**/*', async (socket) => {
      if (new URL(socket.url()).host === new URL(baseURL ?? '').host) {
        socket.connectToServer();
      } else {
        await socket.close();
      }
    });
    await page.goto('/tests/ui/database/contact-mentions.html');
    await expect(
      page.getByRole('grid', { name: 'Sample database' })
    ).toBeVisible({ timeout: 30_000 });
    await cell(page).locator('[data-cell-display]').click();
  });

  test('keeps an inline mention and its surrounding text on save and reopen', async ({
    page,
  }) => {
    const editor = page.getByRole('textbox', { name: 'Edit Notes' });
    await editor.fill(`@literal and @${contactName}`);
    const contact = page
      .locator('[data-mention-item="crm_contact"]')
      .filter({ hasText: contactName });
    await expect(contact).toBeVisible();
    expect(
      await page.evaluate(() => Reflect.get(window, 'companySearchEnabled')?.())
    ).toBe(false);
    await expect(page.locator('[data-mention-item="crm_company"]')).toHaveCount(
      0
    );
    await expect(page.getByRole('button', { name: /^View all/ })).toHaveCount(
      0
    );
    await contact.click();
    await expect(editor.locator('[data-cell-mention]')).toHaveText(contactName);
    await editor.press('End');
    await page.keyboard.insertText('will follow up.');
    await editor.press('Enter');

    const cellDisplay = cell(page).locator('[data-cell-display]');
    await expect(cellDisplay.locator('[data-mention]')).toHaveText(contactName);
    await expect(cellDisplay).toHaveText(
      '@literal and Sample Contact will follow up.'
    );
    await expect
      .poll(() => page.evaluate(() => Reflect.get(window, 'databaseWrites')))
      .toEqual([
        {
          kind: 'cell',
          rowId: 'record',
          columnId: 'notes',
          value: `@literal and <m-document-mention>{"documentId":"${contactId}","documentName":"Sample Contact","blockName":"contact"}</m-document-mention> will follow up.`,
        },
      ]);

    await cellDisplay.press('F2');
    await expect(
      cell(page)
        .getByRole('textbox', { name: 'Edit Notes' })
        .locator('[data-cell-mention]')
    ).toHaveText(contactName);
  });

  test('searches contacts after typing and writes a standalone pick as a typed reference', async ({
    page,
  }) => {
    const editor = page.getByRole('textbox', { name: 'Edit Notes' });
    const contactSearches: string[] = [];
    page.on('request', (request) => {
      if (
        request.method() !== 'POST' ||
        !new URL(request.url()).pathname.endsWith('/items/soup/graphql')
      )
        return;
      const body = request.postDataJSON();
      if (body.operationName === 'CrmContacts') {
        contactSearches.push(
          body.variables?.input?.initial?.filters?.crmContactFilter?.and?.right
            ?.literal?.search ?? ''
        );
      }
    });
    await page.clock.install();
    await editor.fill('@');
    await page.clock.runFor(300);
    expect(contactSearches).toEqual([]);

    await editor.fill(`@${contactName}`);
    await page
      .locator('[data-mention-item="crm_contact"]')
      .filter({ hasText: contactName })
      .click();
    expect(contactSearches).toEqual([contactName]);
    await expect(editor).toHaveCount(0);
    await expect
      .poll(() => page.evaluate(() => Reflect.get(window, 'databaseWrites')))
      .toEqual([
        {
          kind: 'cell',
          rowId: 'record',
          columnId: 'notes',
          value: contactId,
          columnTypes: { notes: { dataType: 'ENTITY', entityType: 'CONTACT' } },
        },
      ]);
  });
});
