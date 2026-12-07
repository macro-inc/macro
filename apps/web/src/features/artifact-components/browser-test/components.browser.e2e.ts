import { expect, type Frame, type Page, test } from '@playwright/test';
import { ELEMENT_SPECS } from '../core/catalog';

/** Console errors, policy violations included, and uncaught errors. */
let problems: string[] = [];

test.beforeEach(({ page }) => {
  problems = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(error.message));
});

test.afterEach(() => {
  expect(problems).toEqual([]);
});

/** The artifact page inside the host page, once it has loaded. */
async function open(page: Page, name = 'page.html'): Promise<Frame> {
  await page.goto(`/?page=${name}`);
  const frame = page
    .frames()
    .find((candidate) => candidate !== page.mainFrame());
  if (!frame) throw new Error('no artifact frame');
  await frame.waitForLoadState('load');
  return frame;
}

/** The id of the element that holds focus: the macro element around the
 * focused control, or the focused element itself. */
async function focused(frame: Frame) {
  return frame.evaluate(() => {
    const element = document.activeElement;
    return element?.closest('[data-macro-ui][id]')?.id ?? element?.id ?? null;
  });
}

async function events(frame: Frame) {
  return frame.evaluate(() => Reflect.get(window, 'events'));
}

test('defines every catalogued element under the artifact policy', async ({
  page,
}) => {
  const frame = await open(page);
  const undefinedTags = await frame.evaluate(
    (tags) => tags.filter((tag) => !customElements.get(tag)),
    ELEMENT_SPECS.map((spec) => spec.tag)
  );
  expect(undefinedTags).toEqual([]);
});

test('leaves the page’s own markup as the page styled it', async ({ page }) => {
  const read = (frame: Frame) =>
    frame.evaluate(() =>
      ['own-button', 'own-span', 'plain'].map((id) => {
        const style = getComputedStyle(document.getElementById(id) as Element);
        return [
          style.display,
          style.padding,
          style.backgroundColor,
          style.borderRadius,
          style.fontSize,
          style.color,
        ].join(' ');
      })
    );
  const without = await read(await open(page, 'plain.html'));
  const withComponents = await read(await open(page, 'page.html'));
  expect(withComponents).toEqual(without);
});

test('a select opens from the keyboard into the styled portal root', async ({
  page,
}) => {
  const frame = await open(page);
  const trigger = frame.locator('#select button');
  await trigger.focus();
  await page.keyboard.press('Enter');
  const listbox = frame.locator('[data-macro-portals] [role="listbox"]');
  await expect(listbox).toBeVisible();
  // Styled by the bundle: the app's option rows are padded and rounded.
  const option = listbox.getByRole('option', { name: 'Week' });
  expect(
    await option.evaluate((element) => {
      const style = getComputedStyle(element);
      return [style.paddingLeft, style.borderRadius];
    })
  ).not.toEqual(['0px', '0px']);
  await expect(listbox.getByRole('option', { name: 'Week' })).toBeFocused();
  // Down from Week skips the disabled Month.
  await page.keyboard.press('ArrowDown');
  await expect(listbox.getByRole('option', { name: 'Year' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(listbox).toBeHidden();
  await expect(frame.locator('#select')).toHaveAttribute('value', 'year');
  expect(await events(frame)).toContain('select year');
  await expect.poll(() => focused(frame)).toBe('select');
});

test('a menu chooses an item from the keyboard and gives focus back', async ({
  page,
}) => {
  const frame = await open(page);
  await frame.locator('#menu button').focus();
  await page.keyboard.press('Enter');
  const menu = frame.locator('[data-macro-portals] [role="menu"]');
  await expect(menu).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'CSV' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(menu.getByRole('menuitem', { name: 'PDF' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  expect(await events(frame)).toContain('menu pdf');
  await expect.poll(() => focused(frame)).toBe('menu');
  await expect(frame.locator('#menu')).not.toHaveAttribute('open');
});

test('a dialog traps focus, closes on Escape and returns focus', async ({
  page,
}) => {
  const frame = await open(page);
  await frame.locator('#open-dialog').click();
  const dialog = frame.locator('[data-macro-portals] [role="dialog"]');
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAccessibleName('Share');
  await expect(dialog.locator('#dialog-input')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  expect(await events(frame)).toContain('dialog close');
  await expect.poll(() => focused(frame)).toBe('open-dialog');
  // The page still finds the dialog's body while it is closed.
  await expect(frame.locator('#dialog-body')).toHaveCount(1);
});

test('a tooltip shows on keyboard focus', async ({ page }) => {
  const frame = await open(page);
  // Kobalte opens a tooltip for keyboard focus, so arrive with Tab.
  await frame.locator('#menu button').focus();
  await page.keyboard.press('Tab');
  expect(await focused(frame)).toBe('tip');
  await expect(
    frame.locator('[data-macro-portals]').getByText('Updated hourly')
  ).toBeVisible();
});

test('a switch toggles with Space and a disabled button takes no focus', async ({
  page,
}) => {
  const frame = await open(page);
  await frame.locator('#switch input').focus();
  await page.keyboard.press('Space');
  expect(await events(frame)).toContain('switch false');
  expect(
    await frame.locator('#disabled button').evaluate((button) => ({
      disabled: (button as HTMLButtonElement).disabled,
    }))
  ).toEqual({ disabled: true });
});

test('the elements follow the viewer’s theme', async ({ page }) => {
  const frame = await open(page);
  const theme = () =>
    frame.evaluate(() => ({
      host: document.getElementById('save')?.getAttribute('data-theme-light'),
      portals: document
        .querySelector('[data-macro-portals]')
        ?.getAttribute('data-theme-light'),
      ink: getComputedStyle(
        document.getElementById('save') as Element
      ).getPropertyValue('--color-ink'),
    }));
  expect(await theme()).toMatchObject({ host: 'true', portals: 'true' });
  await page.evaluate(() =>
    Reflect.apply(Reflect.get(window, 'setTheme'), window, ['dark'])
  );
  await expect.poll(theme).toMatchObject({
    host: 'false',
    portals: 'false',
    ink: '#f0f0f0',
  });
});

test('the catalog’s worked example reads its form', async ({ page }) => {
  const frame = await open(page, 'example.html');
  await frame.getByLabel('Email').fill('ada@example.com');
  await frame.locator('#send button').click();
  expect(await events(frame)).toEqual([
    [
      ['email', 'ada@example.com'],
      ['role', 'member'],
    ],
  ]);
});

test('every catalogued example renders without errors, in both themes', async ({
  page,
}) => {
  const frame = await open(page);
  const unrendered = await frame.evaluate(
    (examples) => {
      const gallery = document.createElement('section');
      gallery.innerHTML = examples
        .map((example) => `<div data-example>${example}</div>`)
        .join('');
      document.body.append(gallery);
      return [...gallery.querySelectorAll('[data-example]')].flatMap(
        (wrapper) =>
          [...wrapper.querySelectorAll('*')]
            .filter((element) => element.localName.startsWith('macro-'))
            .filter((element) => !element.hasAttribute('data-macro-ui'))
            .map((element) => element.localName)
      );
    },
    ELEMENT_SPECS.map((spec) => spec.example)
  );
  expect(unrendered).toEqual([]);
  await page.evaluate(() =>
    Reflect.apply(Reflect.get(window, 'setTheme'), window, ['dark'])
  );
  await expect
    .poll(() =>
      frame.evaluate(() =>
        document
          .querySelector('[data-example] [data-macro-ui]')
          ?.getAttribute('data-theme-light')
      )
    )
    .toBe('false');
});

test('the page’s markup inside an element keeps the page’s tokens', async ({
  page,
}) => {
  const frame = await open(page, 'slots.html');
  const look = await frame.evaluate(() =>
    ['outside', 'inside'].map((id) => {
      const style = getComputedStyle(document.getElementById(id) as Element);
      return [style.borderRadius, style.fontSize, style.boxShadow].join(' ');
    })
  );
  expect(look[1]).toBe(look[0]);
});

test('change events from the page’s fields and nested elements reach the page', async ({
  page,
}) => {
  const frame = await open(page, 'slots.html');
  await frame.locator('#native').selectOption('b');
  await frame.locator('#choice button').click();
  await frame.getByRole('option', { name: 'Two' }).click();
  expect(await events(frame)).toEqual(['native', 'choice']);
});

test('a switch and a select reset with their form and follow a disabled fieldset', async ({
  page,
}) => {
  const frame = await open(page, 'slots.html');
  await frame.getByText('Alerts').click();
  await frame.evaluate(() => {
    Reflect.set(document.getElementById('choice') as Element, 'value', 'three');
  });
  const read = () =>
    frame.evaluate(() => [
      ...new FormData(document.getElementById('form') as HTMLFormElement),
    ]);
  expect(await read()).toEqual([
    ['native', 'a'],
    ['choice', 'three'],
    ['alerts', 'on'],
  ]);
  await frame.evaluate(() =>
    (document.getElementById('form') as HTMLFormElement).reset()
  );
  expect(await read()).toEqual([
    ['native', 'a'],
    ['choice', 'one'],
  ]);
  await frame.getByText('Alerts').click();
  await frame.evaluate(() => {
    (document.getElementById('fieldset') as HTMLFieldSetElement).disabled =
      true;
  });
  expect(await read()).toEqual([
    ['native', 'a'],
    ['choice', 'one'],
  ]);
  await expect(frame.getByRole('switch', { name: 'Alerts' })).toBeDisabled();
});

test('replaced children leave the page, and removed options leave the list', async ({
  page,
}) => {
  const frame = await open(page, 'slots.html');
  await frame.evaluate(() => {
    const dialog = document.getElementById('dialog') as HTMLElement;
    dialog.innerHTML = '<p id="new-body">New body</p>';
    document.querySelector('#choice option[value=two]')?.remove();
  });
  expect(
    await frame.evaluate(() => [
      document.getElementById('old-body')?.isConnected ?? false,
      document.getElementById('new-body')?.isConnected ?? false,
    ])
  ).toEqual([false, true]);
  await frame.locator('#choice button').click();
  await expect(frame.getByRole('listbox').getByRole('option')).toHaveText([
    'One',
    'Three',
  ]);
});
