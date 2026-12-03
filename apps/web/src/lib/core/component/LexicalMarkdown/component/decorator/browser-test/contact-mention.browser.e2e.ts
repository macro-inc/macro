import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/contact-mention.html';
const PERSON =
  'firstname.middlename.lastname.department@subdivision.example.com';

const LAYOUTS = [
  { name: 'desktop', query: '', touch: false, narrow: false },
  {
    name: 'a narrow desktop split',
    query: '?width=360',
    touch: false,
    narrow: true,
  },
  { name: 'phone', query: '', touch: true, narrow: true },
];

/** The message never scrolls sideways, and the chip's face stays inside it. */
async function expectFits(page: Page, label: string, truncates: boolean) {
  const section = page.getByRole('region', { name: label, exact: true });
  const chip = section.locator('[data-contact-mention]');
  await expect(chip).toBeVisible({ timeout: 30_000 });

  const layout = await section.evaluate((element) => {
    const pane = element.closest('[data-testid="pane"]')!;
    const body = element.querySelector('[data-message-content]')!;
    const face = element.querySelector('[data-contact-mention] > span')!;
    const name = face.lastElementChild!;
    const bodyBox = body.getBoundingClientRect();
    const faceBox = face.getBoundingClientRect();
    return {
      paneOverflow: pane.scrollWidth - pane.clientWidth,
      bodyOverflow: body.scrollWidth - body.clientWidth,
      faceInside:
        faceBox.left >= bodyBox.left - 0.5 &&
        faceBox.right <= bodyBox.right + 0.5,
      nameCut: name.scrollWidth > name.clientWidth,
    };
  });
  expect(layout).toEqual({
    paneOverflow: 0,
    bodyOverflow: 0,
    faceInside: true,
    nameCut: truncates,
  });

  // The truncation is pure CSS: the message keeps the height it mounted at.
  await page.evaluate(() => document.fonts.ready);
  await expect(section.getByTestId('height-history')).toHaveText(/^\d+$/);
}

for (const layout of LAYOUTS) {
  test.describe(layout.name, () => {
    test.use(
      layout.touch
        ? {
            viewport: { width: 390, height: 844 },
            hasTouch: true,
            isMobile: true,
          }
        : { viewport: { width: 1280, height: 800 } }
    );

    test(`contact chips open their CRM record on ${layout.name}`, async ({
      page,
    }) => {
      await page.route('https://**', (route) => route.abort());
      await page.route(
        (url) => url.pathname.endsWith('/crm/contacts/by-email'),
        (route) =>
          route.fulfill({
            json:
              new URL(route.request().url()).searchParams.get('email') ===
              'pat@example.com'
                ? { contact: { id: '01a239bd-1c42-7baf-8000-000000000004' } }
                : { contact: null },
          })
      );
      await page.goto(`${fixture}${layout.query}`);
      const chip = (label: string) =>
        page
          .getByRole('region', { name: label, exact: true })
          .locator('[data-contact-mention]');
      const opened = page.getByLabel('Opened split');

      // A company without a domain shows its name.
      await expect(chip('Company without a domain')).toHaveText(
        'Harbor Supply'
      );

      const expected = [
        // A person opens by their CRM id, not their address.
        ['Person', 'contact', '01a239bd-1c42-7baf-8000-000000000001'],
        ['Company', 'company', '01a239bd-1c42-7baf-8000-000000000002'],
        [
          'Company without a domain',
          'company',
          '01a239bd-1c42-7baf-8000-000000000003',
        ],
        // A chip without a CRM id finds the person by address.
        [
          'Person without a CRM id',
          'contact',
          '01a239bd-1c42-7baf-8000-000000000004',
        ],
      ] as const;
      for (const [label, type, id] of expected) {
        await chip(label).click();
        // Leave the chip, so its hover card can't cover the next one.
        await page.mouse.move(0, 0);
        // Desktop opens a mention beside the current split; touch, in place.
        await expect(opened).toHaveText(
          JSON.stringify({ type, id, preferNewSplit: !layout.touch })
        );
      }
    });

    test(`a long contact mention fits the message on ${layout.name}`, async ({
      page,
    }) => {
      await page.route('https://**', (route) => route.abort());
      await page.goto(`${fixture}${layout.query}`);
      // The person's address truncates only where the line is too short for it.
      await expectFits(page, 'Person', layout.narrow);
      await expectFits(page, 'Company', layout.narrow);

      if (layout.touch) return;
      // The hover card shows the whole address, wrapped inside the card.
      await page
        .getByRole('region', { name: 'Person', exact: true })
        .locator('[data-contact-mention]')
        .hover();
      const card = page
        .getByText('Click to view contact details', { exact: true })
        .locator('..');
      const cardBox = (await card.boundingBox())!;
      // The address is both the card's name and its email line here.
      const lines = card.getByText(PERSON, { exact: true });
      await expect(lines).toHaveCount(2);
      for (const line of await lines.all()) {
        const box = (await line.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(cardBox.x);
        expect(box.x + box.width).toBeLessThanOrEqual(
          cardBox.x + cardBox.width
        );
        // Wrapped, not run past its line box and cut off by the card.
        const overflow = await line.evaluate(
          (element) => element.scrollWidth - element.clientWidth
        );
        expect(overflow).toBe(0);
      }
    });
  });
}
