import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/components/list/browser-test/list-enter.html';

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

async function open(page: Page, list: string) {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(`${fixture}?list=${list}`, { waitUntil: 'networkidle' });

  // The first load of a fresh Vite server transforms the app's modules.
  await expect(page.getByTestId('opened')).toBeAttached({ timeout: 45000 });
  return {
    opened: page.getByTestId('opened'),
    tutorial: page.getByTestId('tutorial'),
    pressed: page.getByTestId('pressed'),
  };
}

const LISTS = [
  {
    list: 'tasks',
    name: 'Tasks',
    element: (page: Page) => page.getByRole('grid', { name: 'Tasks' }),
    control: 'All tasks',
  },
  {
    list: 'home',
    name: 'Home',
    element: (page: Page) => page.getByRole('grid', { name: 'Home' }),
    control: 'Filter Home',
  },
  {
    list: 'chat',
    name: 'Chat',
    element: (page: Page) => page.getByRole('tree', { name: 'Conversations' }),
    control: 'Call',
  },
  {
    list: 'reviews',
    name: 'Reviews',
    element: (page: Page) => page.getByRole('group', { name: 'Pull requests' }),
    control: 'Filter reviews',
  },
];

for (const { list, name, element, control } of LISTS) {
  test.describe(name, () => {
    test('Enter from the list opens the highlighted item', async ({ page }) => {
      const { opened } = await open(page, list);

      await element(page).focus();
      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('Budget 2026');
    });

    test('Enter on the tutorial plays it, and on its Dismiss dismisses it', async ({
      page,
    }) => {
      const { opened, tutorial } = await open(page, list);

      await page
        .getByRole('button', { name: /Learn how to use Macro Lists/ })
        .focus();
      await page.keyboard.press('Enter');
      await expect(tutorial).toHaveText('playing');

      await page.getByRole('button', { name: 'Dismiss' }).focus();
      await page.keyboard.press('Enter');
      await expect(tutorial).toHaveText('dismissed');
      await expect(opened).toBeEmpty();
    });

    test(`Enter and Shift+Enter on ${control} press it, as a click does`, async ({
      page,
    }) => {
      const { opened, pressed } = await open(page, list);
      const button = page.getByRole('button', { name: control, exact: true });

      await button.focus();
      await page.keyboard.press('Enter');
      await expect(pressed).toHaveText(control);

      await page.keyboard.press('Shift+Enter');
      await expect(opened).toBeEmpty();
    });

    test(`after a click on ${control}, Down moves into the list and Enter opens the item it lands on`, async ({
      page,
    }) => {
      const { opened } = await open(page, list);
      await page.getByRole('button', { name: control, exact: true }).click();
      await page.keyboard.press('ArrowDown');
      await expect(element(page)).toBeFocused();

      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('Hiring plan');
    });

    test('an arrow at the end of the list still moves the keyboard into it', async ({
      page,
    }) => {
      const { opened } = await open(page, list);

      await page.getByRole('button', { name: control, exact: true }).click();
      await page.keyboard.press('ArrowUp');
      await expect(element(page)).toBeFocused();

      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('Budget 2026');
    });
  });
}

for (const { end, keys } of [
  { end: 'first', keys: ['k', 'Home', 'ArrowUp'] },
  { end: 'last', keys: ['j', 'End', 'ArrowDown'] },
]) {
  for (const target of ['its text', 'its Reply button']) {
    test(`Home: on the ${end} row, ${keys.join(', ')} after a click on ${target} leave the keyboard in the preview, and its own keys still reach it`, async ({
      page,
    }) => {
      const { pressed } = await open(page, 'home');
      if (end === 'last') {
        await page.getByRole('grid', { name: 'Home' }).focus();
        await page.keyboard.press('End');
      }
      const preview = page.getByRole('region', { name: 'Preview' });
      const focused =
        target === 'its text'
          ? preview
          : preview.getByRole('button', { name: 'Reply' });
      await (target === 'its text'
        ? preview.getByText('Three messages in this thread')
        : focused
      ).click();
      await expect(focused).toBeFocused();

      for (const key of keys) {
        await page.keyboard.press(key);
        await expect(focused).toBeFocused();
      }
      await page.keyboard.press('n');
      await expect(pressed).toHaveText('Next message');
    });
  }
}

test.describe("Home's start screen", () => {
  for (const control of ['Filter Home', 'Search Home']) {
    test(`Enter on ${control} presses it instead of moving into the chat box`, async ({
      page,
    }) => {
      const { pressed } = await open(page, 'home-start');

      await page.getByRole('button', { name: control }).focus();
      await page.keyboard.press('Enter');
      await expect(pressed).toHaveText(control);
      await expect(
        page.getByRole('textbox', { name: 'Chat' })
      ).not.toBeFocused();
    });
  }

  test('Enter on the tutorial plays it, and on its Dismiss dismisses it', async ({
    page,
  }) => {
    const { tutorial } = await open(page, 'home-start');
    const chat = page.getByRole('textbox', { name: 'Chat' });

    await page
      .getByRole('button', { name: /Learn how to use Macro Lists/ })
      .focus();
    await page.keyboard.press('Enter');
    await expect(tutorial).toHaveText('playing');
    await expect(chat).not.toBeFocused();

    await page.getByRole('button', { name: 'Dismiss' }).focus();
    await page.keyboard.press('Enter');
    await expect(tutorial).toHaveText('dismissed');
    await expect(chat).not.toBeFocused();
  });

  test('Enter elsewhere on the screen moves into the chat box', async ({
    page,
  }) => {
    const { pressed } = await open(page, 'home-start');

    await page.getByRole('region', { name: 'Start' }).focus();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('textbox', { name: 'Chat' })).toBeFocused();
    await expect(pressed).toBeEmpty();
  });
});

test('Home: an arrow that moves the highlight from the preview brings the keyboard into the list', async ({
  page,
}) => {
  const { opened } = await open(page, 'home');
  const preview = page.getByRole('region', { name: 'Preview' });
  await preview.getByText('Three messages in this thread').click();

  await page.keyboard.press('j');
  await expect(page.getByRole('grid', { name: 'Home' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Hiring plan');
});

for (const list of ['tasks', 'reviews']) {
  test(`${list}: Enter on a row's checkbox that a click left focused still opens the item`, async ({
    page,
  }) => {
    const { opened } = await open(page, list);
    const checkbox = page.getByRole('checkbox').nth(1);

    await checkbox.click();
    await expect(checkbox).toBeFocused();
    await expect(page.getByTestId('checked')).toHaveText('Hiring plan');

    await page.keyboard.press('Enter');
    await expect(opened).toHaveText('Hiring plan');

    await page.keyboard.press('Shift+Enter');
    await expect(opened).toHaveText('Hiring plan in a new split');
  });
}

test('Tasks: an arrow held while a page loads still moves the keyboard into the list', async ({
  page,
}) => {
  const { opened } = await open(page, 'tasks&hold');

  await page.getByRole('button', { name: 'All tasks', exact: true }).click();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
});

test('Tasks: Shift+Down after a click on a pane control moves the keyboard into the list', async ({
  page,
}) => {
  const { opened, pressed } = await open(page, 'tasks');

  await page.getByRole('button', { name: 'All tasks', exact: true }).click();
  await expect(pressed).toHaveText('All tasks');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeFocused();

  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Hiring plan');
});

test("Tasks: Enter on Retry in a group's row that loads more retries", async ({
  page,
}) => {
  const { opened, pressed } = await open(page, 'tasks');

  await page.getByRole('button', { name: 'Retry', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(pressed).toHaveText('Retry');
  await expect(opened).toBeEmpty();
});

test('Tasks: Enter on a column header sorts instead of opening the task', async ({
  page,
}) => {
  const { opened } = await open(page, 'tasks');

  await page.getByRole('button', { name: 'Task', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('sorted')).toHaveText('Task');
  await expect(opened).toBeEmpty();
});

test("Chat: Enter on a focused row leaves it to the list's highlight", async ({
  page,
}) => {
  const { opened, pressed } = await open(page, 'chat');

  await page.getByRole('treeitem', { name: 'Roadmap' }).focus();
  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
  await expect(pressed).toBeEmpty();
});

test('a list that does not pass its element still takes Enter over a pane control', async ({
  page,
}) => {
  const { opened, pressed } = await open(page, 'plain');

  await page.getByRole('button', { name: 'Filter', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(opened).toHaveText('Budget 2026');
  await expect(pressed).toBeEmpty();
});

test.describe('Projects', () => {
  const grid = (page: Page) => page.getByRole('grid', { name: 'Projects' });

  test('Enter from the list opens the highlighted project', async ({
    page,
  }) => {
    const { opened } = await open(page, 'projects');

    await grid(page).focus();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(opened).toHaveText('Budget 2026');
  });

  test('Enter on Sort presses it, and neither Enter nor Shift+Enter there opens the highlighted project', async ({
    page,
  }) => {
    const { opened, pressed } = await open(page, 'projects');

    await grid(page).focus();
    await page.keyboard.press('ArrowDown');
    await page.getByRole('button', { name: 'Sort', exact: true }).focus();
    await page.keyboard.press('Enter');
    await expect(pressed).toHaveText('Sort');

    await page.keyboard.press('Shift+Enter');
    await expect(opened).toBeEmpty();
  });

  test('Enter on Load more projects loads more instead of opening the highlighted project', async ({
    page,
  }) => {
    const { opened } = await open(page, 'projects&more');

    await grid(page).getByText('Budget 2026').hover();
    await page.getByRole('button', { name: 'Load more projects' }).focus();
    await page.keyboard.press('Enter');
    await expect(opened).toBeEmpty();
  });
});

test.describe('beside the Soup list keys', () => {
  test('Enter from the list opens the highlighted item', async ({ page }) => {
    const { opened, tutorial } = await open(page, 'soup');

    await page.getByRole('grid', { name: 'Companies' }).focus();
    await page.keyboard.press('Enter');
    await expect(opened).toHaveText('Budget 2026');
    await expect(tutorial).toBeEmpty();
  });

  for (const control of ['Filter', 'Sort', 'Actions', 'Clear']) {
    test(`Enter on ${control} presses it instead of opening the highlighted item`, async ({
      page,
    }) => {
      const { opened, pressed } = await open(page, 'soup');

      await page.getByRole('button', { name: control, exact: true }).focus();
      await page.keyboard.press('Enter');
      await expect(pressed).toHaveText(control);
      await expect(opened).toBeEmpty();
    });
  }

  for (const key of ['Home', 'End']) {
    test(`${key} after a click on Sort moves the keyboard back into the list`, async ({
      page,
    }) => {
      const { opened, pressed } = await open(page, 'soup');
      const sort = page.getByRole('button', { name: 'Sort', exact: true });

      await sort.click();
      await expect(pressed).toHaveText('Sort');
      await expect(sort).toBeFocused();
      await page.keyboard.press(key);
      await expect(page.getByTestId('soup-view')).toBeFocused();

      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('Budget 2026');
    });
  }

  test('Shift+Enter on Filter presses it instead of opening the highlighted item', async ({
    page,
  }) => {
    const { pressed } = await open(page, 'soup');

    await page.getByRole('button', { name: 'Filter', exact: true }).focus();
    await page.keyboard.press('Shift+Enter');
    await expect(pressed).toHaveText('Filter');
  });

  test("Enter on a row's checkbox that a click left focused still opens the item", async ({
    page,
  }) => {
    const { opened, pressed } = await open(page, 'soup');
    const checkbox = page
      .getByRole('grid', { name: 'Companies' })
      .getByRole('checkbox');

    await checkbox.click();
    await expect(checkbox).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(opened).toHaveText('Budget 2026');
    await expect(pressed).toBeEmpty();
  });

  test("Enter on a row's reminder button presses it", async ({ page }) => {
    const { opened, pressed } = await open(page, 'soup');

    await page.getByRole('button', { name: 'Remind me', exact: true }).focus();
    await page.keyboard.press('Enter');
    await expect(pressed).toHaveText('Remind me');
    await expect(opened).toBeEmpty();
  });

  for (const product of ['Docs', 'CRM', 'Calls']) {
    test(`Enter plays the ${product} tutorial and its Dismiss dismisses it`, async ({
      page,
    }) => {
      const { opened, tutorial } = await open(page, 'soup');
      const play = page.getByRole('button', {
        name: new RegExp(`Learn how to use Macro ${product}`),
      });

      await play.focus();
      await page.keyboard.press('Enter');
      await expect(tutorial).toHaveText('playing');

      await page
        .locator('[class*="group/tutorial"]', { has: play })
        .getByRole('button', { name: 'Dismiss' })
        .focus();
      await page.keyboard.press('Enter');
      await expect(tutorial).toHaveText('dismissed');
      await expect(opened).toBeEmpty();
    });
  }
});

const TOOLBAR_LISTS = [
  {
    list: 'tasks',
    name: 'Tasks',
    target: (page: Page) => page.getByRole('grid', { name: 'Tasks' }),
    checkbox: (page: Page) =>
      page.getByRole('grid', { name: 'Tasks' }).getByRole('checkbox').first(),
    elsewhere: 'All tasks',
  },
  {
    list: 'soup',
    name: 'Soup list',
    target: (page: Page) => page.getByTestId('soup-view'),
    checkbox: (page: Page) =>
      page.getByRole('grid', { name: 'Companies' }).getByRole('checkbox'),
    elsewhere: 'Filter',
  },
  {
    list: 'projects',
    name: 'Projects',
    target: (page: Page) => page.getByRole('grid', { name: 'Projects' }),
    checkbox: (page: Page) =>
      page
        .getByRole('grid', { name: 'Projects' })
        .getByRole('checkbox')
        .first(),
    elsewhere: 'Sort',
  },
];

const clearButton = (page: Page) =>
  page.getByRole('button', { name: /^Clear\s*esc/i });

const CLEARS: [string, (page: Page) => Promise<void>][] = [
  ['A click on Clear', (page) => clearButton(page).click()],
  [
    'A click on the close button',
    (page) => page.getByRole('button', { name: 'Clear selection' }).click(),
  ],
  [
    'Enter on Clear',
    async (page) => {
      await clearButton(page).focus();
      await page.keyboard.press('Enter');
    },
  ],
  [
    'Escape on Clear',
    async (page) => {
      await clearButton(page).focus();
      await page.keyboard.press('Escape');
    },
  ],
];

test.describe('the selection toolbar', () => {
  for (const { list, name, target, checkbox, elsewhere } of TOOLBAR_LISTS) {
    for (const [how, clear] of CLEARS) {
      test(`${name}: ${how} hands the keyboard back to the list`, async ({
        page,
      }) => {
        const { opened } = await open(page, list);

        await checkbox(page).click();
        await expect(clearButton(page)).toBeVisible();
        await clear(page);
        await expect(clearButton(page)).toHaveCount(0);
        await expect(target(page)).toBeFocused();
        await expect(opened).toBeEmpty();

        await page.keyboard.press('Enter');
        await expect(opened).toHaveText('Budget 2026');
      });
    }

    test(`${name}: a click on Clear that leaves it unfocused, as Safari's does, hands the keyboard back to the list`, async ({
      page,
    }) => {
      const { opened } = await open(page, list);

      await checkbox(page).click();
      // Safari and Firefox on macOS focus the nearest focusable ancestor, the
      // split's own element, instead of the button.
      await clearButton(page).evaluate((button) => {
        const split = button.closest<HTMLElement>('[data-split-panel]');
        if (split) split.tabIndex = -1;
        button.addEventListener(
          'mousedown',
          (event) => {
            event.preventDefault();
            split?.focus();
          },
          { once: true }
        );
      });
      await clearButton(page).click();
      await expect(clearButton(page)).toHaveCount(0);
      await expect(target(page)).toBeFocused();

      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('Budget 2026');
    });

    test(`${name}: clearing from a control beside the list leaves it focused`, async ({
      page,
    }) => {
      await open(page, list);
      const control = page.getByRole('button', {
        name: elsewhere,
        exact: true,
      });

      await checkbox(page).click();
      await control.click();
      await page.keyboard.press('Escape');
      await expect(clearButton(page)).toHaveCount(0);
      await expect(control).toBeFocused();
    });
  }
});
