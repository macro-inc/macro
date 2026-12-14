import {
  type Browser,
  expect,
  type Locator,
  type Page,
  test,
} from '@playwright/test';

const LONG = {
  name: 'Northwind Regional Logistics and Freight Holdings',
  domain: 'northwind-regional-logistics.example',
};
const SHORT = {
  name: 'Ox',
  domain: 'a-rather-long-domain-for-the-layout-check.example',
};

async function openFixture(browser: Browser, phone: boolean, query = '') {
  const context = await browser.newContext({
    viewport: { width: phone ? 390 : 1280, height: 800 },
    isMobile: phone,
    hasTouch: phone,
  });
  const page = await context.newPage();
  // This fixture renders only the production picker and styles, never a backend.
  const origin = new URL(test.info().project.use.baseURL!).origin;
  await page.route(
    (url) =>
      url.origin !== origin ||
      /^\/(cognition|api|graphql|auth)(\/|$)/.test(url.pathname),
    (route) => route.fulfill({ status: 404, body: '' })
  );
  await page.goto(`/tests/ui/database/company-select.html${query}`);
  const press = (target: Locator) => (phone ? target.tap() : target.click());
  // The menu is narrower than the dialog and lines up with the picker's left
  // edge, so a field's right end stays uncovered on either side of it.
  const pressRightEnd = async (target: Locator) => {
    const box = (await target.boundingBox())!;
    const position = { x: box.width - 6, y: box.height / 2 };
    return phone ? target.tap({ position }) : target.click({ position });
  };
  return { context, page, press, pressRightEnd };
}

/**
 * Waits a few frames, as a person does between keys. A phone sheet's focus
 * trap picks up a newly opened menu two frames after it renders.
 */
function nextFrames(page: Page) {
  return page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        let frames = 4;
        const tick = () => (--frames ? requestAnimationFrame(tick) : resolve());
        requestAnimationFrame(tick);
      })
  );
}

type Part = {
  left: number;
  right: number;
  width: number;
  cut: boolean;
  ellipsis: boolean;
};

/** Measures a row's name and domain, found by their whole text. */
function measureTexts(
  row: Locator,
  texts: { name: string; domain: string }
): Promise<{ row: Part; name: Part; domain: Part; caret?: Part }> {
  return row.evaluate((element, wanted) => {
    const part = (box: Element) => {
      const rect = box.getBoundingClientRect();
      return {
        left: rect.left,
        right: rect.right,
        width: rect.width,
        cut: box.scrollWidth > box.clientWidth,
        ellipsis: getComputedStyle(box).textOverflow === 'ellipsis',
      };
    };
    const byText = (text: string) =>
      [...element.querySelectorAll('*')].findLast(
        (child) => child.textContent === text
      )!;
    const icons = element.querySelectorAll('svg');
    return {
      row: part(element),
      name: part(byText(wanted.name)),
      domain: part(byText(wanted.domain)),
      caret: icons.length ? part(icons[icons.length - 1]) : undefined,
    };
  }, texts);
}

for (const phone of [true, false]) {
  const device = phone ? 'a phone' : 'desktop';

  test(`a chosen company's name and domain fit their row on ${device}`, async ({
    browser,
  }) => {
    const { context, page } = await openFixture(browser, phone);
    try {
      await expect(
        page.getByRole('button', { name: `Company: ${LONG.name}` })
      ).toBeVisible({ timeout: 60_000 });
      await page.evaluate(() => document.fonts.ready);
      for (const [label, texts] of [
        ['Long company', LONG],
        ['Short company', SHORT],
      ] as const) {
        const region = page.getByRole('region', { name: label, exact: true });
        const row = await region.boundingBox();
        const trigger = region.getByRole('button', {
          name: `Company: ${texts.name}`,
        });
        const geometry = await measureTexts(trigger, texts);
        expect(row).not.toBeNull();
        expect(geometry.row.right).toBeLessThanOrEqual(row!.x + row!.width + 1);
        expect(geometry.caret!.right).toBeLessThanOrEqual(
          geometry.row.right + 1
        );
        expect(geometry.caret!.left).toBeGreaterThanOrEqual(
          geometry.domain.right - 1
        );
        // The domain takes only the room the name leaves: the name is cut
        // only once the domain is gone.
        if (geometry.name.cut) expect(geometry.domain.width).toBeLessThan(1);
        if (!phone) {
          expect(geometry.name.cut).toBe(false);
          expect(geometry.domain.cut).toBe(false);
        } else if (texts === LONG) {
          expect(geometry.name.cut && geometry.name.ellipsis).toBe(true);
        } else {
          expect(geometry.name.cut).toBe(false);
          expect(geometry.domain.cut && geometry.domain.ellipsis).toBe(true);
        }
      }
    } finally {
      await context.close();
    }
  });

  test(`a refused company is marked and described, and New contact's are not, on ${device}`, async ({
    browser,
  }) => {
    const { context, page } = await openFixture(browser, phone);
    try {
      const refused = page
        .getByRole('region', { name: 'Refused company', exact: true })
        .getByRole('button', { name: 'Choose a company' });
      await expect(refused).toBeVisible({ timeout: 60_000 });
      await expect(refused).toHaveAttribute('aria-invalid', 'true');
      await expect(refused).toHaveAccessibleDescription(
        'Choose a company for this contact'
      );
      const valid = page.getByRole('button', {
        name: `Company: ${LONG.name}`,
      });
      await expect(valid).not.toHaveAttribute('aria-invalid');
      await expect(valid).not.toHaveAttribute('aria-describedby');
      const colors = await page.evaluate(() => {
        const border = (element: Element | null) =>
          element ? getComputedStyle(element).borderTopColor : '';
        return {
          refused: border(
            document.querySelector('button[aria-invalid="true"]')
          ),
          valid: border(
            document.querySelector('button:not([aria-invalid])[aria-label]')
          ),
          failure: getComputedStyle(
            document.getElementById('refused-company-message')!
          ).color,
        };
      });
      expect(colors.refused).toBe(colors.failure);
      expect(colors.valid).not.toBe(colors.failure);
    } finally {
      await context.close();
    }
  });

  test(`the company list keeps a short name whole on ${device}`, async ({
    browser,
  }) => {
    const { context, page, press } = await openFixture(browser, phone);
    try {
      const trigger = page.getByRole('button', {
        name: `Company: ${LONG.name}`,
      });
      await expect(trigger).toBeVisible({ timeout: 60_000 });
      await page.evaluate(() => document.fonts.ready);
      await press(trigger);
      const listbox = page.getByRole('listbox');
      await expect(listbox).toBeVisible();
      const shortRow = await measureTexts(
        listbox.getByRole('option', { name: SHORT.name, exact: true }),
        SHORT
      );
      expect(shortRow.name.cut).toBe(false);
      expect(shortRow.domain.cut && shortRow.domain.ellipsis).toBe(true);
      const longRow = await measureTexts(
        listbox.getByRole('option', { name: LONG.name, exact: true }),
        LONG
      );
      expect(longRow.name.cut).toBe(true);
      expect(longRow.domain.width).toBeLessThan(1);
    } finally {
      await context.close();
    }
  });

  test(`a press above the dialog closes only an open list or menu on ${device}`, async ({
    browser,
  }) => {
    const { context, page, press } = await openFixture(
      browser,
      phone,
      '?view=dialog'
    );
    try {
      const trigger = page.getByRole('button', { name: /^Company: / });
      const dialogOpen = () =>
        page.evaluate(() => document.body.dataset.dialogOpen);
      // The scrim above a phone's sheet, tapped, or around the desktop
      // dialog, clicked.
      const [x, y] = phone ? [195, 24] : [16, 16];
      const pointers = phone ? ['touch'] : ['mouse'];
      const popups = [
        {
          name: 'company list',
          open: () => press(trigger),
          popup: page.getByRole('listbox'),
        },
        {
          name: 'company list with no match',
          open: async () => {
            await press(trigger);
            await expect(page.getByRole('listbox')).toBeVisible();
            await page.keyboard.type('zzzz');
          },
          popup: page.getByText('zzzz'),
        },
        {
          name: 'visibility menu',
          open: () =>
            press(page.getByRole('button', { name: /^Who can see this/ })),
          popup: page.getByRole('menu'),
        },
      ];
      if (phone) {
        // Safari on iOS sends a tap's click, at which the popup closes, only
        // to an element with its own click listener; Chromium always sends it.
        await expect(trigger).toBeVisible({ timeout: 60_000 });
        const cdp = await context.newCDPSession(page);
        const { result } = await cdp.send('Runtime.evaluate', {
          expression: `document.querySelector('[data-corvu-drawer-overlay]')`,
        });
        const { listeners } = await cdp.send('DOMDebugger.getEventListeners', {
          objectId: result.objectId!,
        });
        expect(listeners.map((listener) => listener.type)).toContain('click');
      }
      for (const pointer of pointers)
        for (const { name, open, popup } of popups) {
          const pressAbove = () =>
            pointer === 'touch'
              ? page.touchscreen.tap(x, y)
              : page.mouse.click(x, y);
          const message = `${name} by ${pointer}`;
          if ((await dialogOpen()) !== 'true')
            await press(page.getByRole('button', { name: 'Open New contact' }));
          await expect(trigger).toBeVisible({ timeout: 60_000 });
          await open();
          await expect(popup, message).toBeVisible();
          await nextFrames(page);

          await pressAbove();
          await expect(popup, message).toBeHidden();
          await page.waitForTimeout(300);
          expect(await dialogOpen(), message).toBe('true');

          await pressAbove();
          await expect.poll(dialogOpen, { message }).toBe('false');
        }

      const visibility = page.getByRole('button', {
        name: /^Who can see this/,
      });
      const pressOutside = () =>
        phone ? page.touchscreen.tap(x, y) : page.mouse.click(x, y);
      const reopenDialog = async () => {
        if ((await dialogOpen()) !== 'true')
          await press(page.getByRole('button', { name: 'Open New contact' }));
        await expect(visibility).toBeVisible();
      };

      // A pick in the visibility menu, which sits outside the sheet, keeps it,
      // and the next press above closes it.
      await reopenDialog();
      await press(visibility);
      await expect(page.getByRole('menu')).toBeVisible();
      await nextFrames(page);
      await press(page.getByRole('menuitemradio').last());
      await expect(page.getByRole('menu')).toBeHidden();
      await page.waitForTimeout(300);
      expect(await dialogOpen()).toBe('true');
      await pressOutside();
      await expect.poll(dialogOpen, { message: 'after a pick' }).toBe('false');

      if (phone) return;
      // Focus back on the visibility button, after Escape closes its menu or
      // by Tab, leaves one click above to close the dialog, even once a few
      // frames have passed for anything focus opens on the button.
      await reopenDialog();
      await press(visibility);
      await expect(page.getByRole('menu')).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(page.getByRole('menu')).toBeHidden();
      await expect(visibility).toBeFocused();
      await nextFrames(page);
      expect(await dialogOpen()).toBe('true');
      await pressOutside();
      await expect.poll(dialogOpen, { message: 'after Escape' }).toBe('false');

      await reopenDialog();
      // The dialog opens on its first field.
      await expect(page.getByRole('textbox', { name: 'Email' })).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(trigger).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(visibility).toBeFocused();
      await nextFrames(page);
      await pressOutside();
      await expect.poll(dialogOpen, { message: 'after Tab' }).toBe('false');
    } finally {
      await context.close();
    }
  });

  test(`only a pick, Escape, Tab or Shift+Tab return focus to the company on ${device}`, async ({
    browser,
  }) => {
    const { context, page, press, pressRightEnd } = await openFixture(
      browser,
      phone,
      '?view=dialog'
    );
    try {
      const trigger = page.getByRole('button', { name: /^Company: / });
      const email = page.getByRole('textbox', { name: 'Email' });
      const listbox = page.getByRole('listbox');
      const dialogOpen = () =>
        page.evaluate(() => document.body.dataset.dialogOpen);
      const openAndType = async () => {
        await press(trigger);
        await expect(listbox).toBeVisible();
        await page.keyboard.type('Ox');
        await nextFrames(page);
      };
      await expect(trigger).toBeVisible({ timeout: 60_000 });
      if (phone)
        await expect(page.locator('[data-corvu-drawer-content]')).toHaveCount(
          1
        );

      // A press on another field leaves focus on that field.
      await openAndType();
      await pressRightEnd(email);
      await expect(listbox).toBeHidden();
      await expect(email).toBeFocused();
      // The menu returns focus after it has gone, so check it stays put.
      await page.waitForTimeout(300);
      await expect(email).toBeFocused();
      expect(await dialogOpen()).toBe('true');

      // A press on blank space inside the dialog keeps the dialog open with
      // focus inside it, and not back on the company.
      await openAndType();
      await pressRightEnd(page.getByText('Blank space'));
      await expect(listbox).toBeHidden();
      await page.waitForTimeout(300);
      await expect(trigger).not.toBeFocused();
      expect(await dialogOpen()).toBe('true');
      expect(
        await page.evaluate(
          () =>
            document.activeElement !== document.body &&
            document.activeElement?.closest('[role="dialog"]') !== null
        )
      ).toBe(true);

      // Escape and Tab close only the list and return to the company, also
      // where Tab from the search would wrap through a phone sheet.
      for (const key of ['Escape', 'Tab', 'Shift+Tab']) {
        await openAndType();
        await page.keyboard.press(key);
        await expect(listbox).toBeHidden();
        await expect(trigger).toBeFocused();
        expect(await dialogOpen()).toBe('true');
      }

      // A pick returns to the company, which now shows the pick.
      await openAndType();
      await page.keyboard.press('Enter');
      await expect(listbox).toBeHidden();
      await expect(
        page.getByRole('button', { name: `Company: ${SHORT.name}` })
      ).toBeFocused();
      expect(await dialogOpen()).toBe('true');
    } finally {
      await context.close();
    }
  });
}
