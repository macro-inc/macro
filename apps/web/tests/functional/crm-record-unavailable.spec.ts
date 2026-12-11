import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-record-unavailable/index.html';

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
});

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
});

for (const {
  record,
  message,
  skeletonLabel,
  coldBackLabel,
  listTab,
  titleLabel,
  loadedName,
  detailsLabel,
} of [
  {
    record: 'company',
    message: 'This company couldn’t be loaded.',
    skeletonLabel: 'Loading company',
    coldBackLabel: 'Back to Companies',
    listTab: 'active',
    titleLabel: 'Company name',
    loadedName: 'Example Co',
    detailsLabel: 'Company details',
  },
  {
    record: 'contact',
    message: 'This contact couldn’t be loaded.',
    skeletonLabel: 'Loading contact',
    coldBackLabel: 'Back to People',
    listTab: 'people',
    titleLabel: 'Contact name',
    loadedName: 'Example Contact',
    detailsLabel: 'Contact details',
  },
] as const) {
  test(`phone ${record} page leaves its skeleton on a failed read and offers Try again and a cold-link back action`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?record=${record}&phase=pending&history=0`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);

    await expect(
      page.getByRole('status', { name: skeletonLabel, exact: true })
    ).toBeVisible();
    await expect(
      page.getByRole('status', {
        name: `${skeletonLabel} details`,
        exact: true,
      })
    ).toBeVisible();

    await page.getByRole('button', { name: 'Fail read' }).click();

    const alert = page.getByRole('alert');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);
    await expect(
      page.getByRole('status', { name: skeletonLabel, exact: true })
    ).toHaveCount(0);
    await expect(
      page.getByRole('status', {
        name: `${skeletonLabel} details`,
        exact: true,
      })
    ).toHaveCount(0);

    // Switching tabs while unavailable must keep the error state, not a tab skeleton.
    await page.getByRole('button', { name: 'Switch to tasks' }).click();
    await expect(alert).toContainText(message);
    await expect(
      page.getByRole('status', { name: 'Loading tasks' })
    ).toHaveCount(0);
    await page.getByRole('button', { name: 'Switch to overview' }).click();

    await alert.getByRole('button', { name: coldBackLabel }).click();
    await expect(page.getByTestId('back-log')).toHaveText(
      `replace:companies:${listTab}:true`
    );

    const beforeRetry = Number(
      await page.getByTestId('read-count').textContent()
    );
    await page.getByRole('button', { name: 'Allow retry recovery' }).click();
    await alert.getByRole('button', { name: 'Try again' }).click();
    await expect
      .poll(async () =>
        Number(await page.getByTestId('read-count').textContent())
      )
      .toBeGreaterThan(beforeRetry);
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );

    // A transient background refetch error keeps the already-loaded record on
    // screen (FE-48), while a not-found/forbidden refetch switches to the
    // unavailable state.
    await page.getByRole('button', { name: 'Fail transient refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('1');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );

    await page.getByRole('button', { name: 'Fail not-found refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('2');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    // A transient retry failure after NOT_FOUND must not resurrect the old record.
    await page.getByRole('button', { name: 'Fail transient refetch' }).click();
    await expect(page.getByTestId('refetch-settled')).toHaveText('3');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    await page.getByRole('button', { name: 'Allow retry recovery' }).click();
    await alert.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );
  });

  test(`phone ${record} page puts its actions on their own line, Archive after Add to pipeline`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );

    const actions = page.getByLabel(detailsLabel, { exact: true });
    await expect(
      actions.getByRole('button', { name: 'Archive', exact: true })
    ).toBeVisible();
    const names = await actions
      .getByRole('button')
      .evaluateAll((buttons) =>
        buttons.map((button) => button.textContent?.trim())
      );
    expect(names.slice(-2)).toEqual(['Add to pipeline', 'Archive']);

    const tops = await actions
      .getByRole('button')
      .evaluateAll((buttons) =>
        buttons.map((button) => Math.round(button.getBoundingClientRect().top))
      );
    const actionTops = tops.slice(-4);
    expect(new Set(actionTops).size).toBe(1);
    expect(actionTops[0]).toBeGreaterThan(tops[0]);
  });

  test(`phone ${record} Archive and Restore trade places and focus while an archive still refreshes`, async ({
    page,
  }) => {
    await page.goto(
      `${fixture}?record=${record}&phase=loaded&history=0&admin=1&hold=archive`
    );
    await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
      loadedName
    );
    const archive = page
      .getByLabel(detailsLabel, { exact: true })
      .getByRole('button', { name: 'Archive', exact: true });
    const restore = page.getByRole('button', { name: 'Restore', exact: true });
    const noun = record === 'company' ? 'company' : 'person';
    await expect(restore).toHaveCount(0);

    await archive.focus();
    await page.keyboard.press('Enter');
    await page
      .getByRole('dialog')
      .filter({ has: page.getByText(`Archive ${noun}?`, { exact: true }) })
      .getByRole('button', { name: 'Archive', exact: true })
      .click();
    await expect(restore).toBeFocused();
    await expect(archive).toHaveCount(0);

    await page.keyboard.press('Enter');
    if (record === 'company') {
      await page
        .getByRole('dialog')
        .filter({ has: page.getByText('Restore company?', { exact: true }) })
        .getByRole('button', { name: 'Restore', exact: true })
        .click();
    }
    await expect(archive).toBeEnabled();
    await expect(archive).toBeFocused();
    await expect(restore).toHaveCount(0);
  });

  for (const device of ['phone', 'desktop'] as const) {
    test.describe(`${device} ${record} archive before the server answers`, () => {
      if (device === 'desktop')
        test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

      test(`${device} ${record} Archive shows it is in progress until the server confirms it`, async ({
        page,
      }) => {
        await page.goto(
          `${fixture}?record=${record}&phase=loaded&history=0&admin=1&hold=write`
        );
        await expect(
          page.getByRole('textbox', { name: titleLabel })
        ).toHaveValue(loadedName);
        const control = page.locator('[data-crm-visibility-record]');
        const noun = record === 'company' ? 'company' : 'person';
        await page
          .getByLabel(detailsLabel, { exact: true })
          .getByRole('button', { name: 'Archive', exact: true })
          .focus();
        await page.keyboard.press('Enter');
        const dialog = page
          .getByRole('dialog')
          .filter({ has: page.getByText(`Archive ${noun}?`, { exact: true }) });
        const confirm = dialog.getByRole('button', {
          name: 'Archive',
          exact: true,
        });
        if (device === 'phone') await confirm.tap();
        else await confirm.click();

        await expect(control).toHaveAttribute('aria-busy', 'true');
        await expect(confirm).toBeDisabled();
        if (device === 'desktop')
          await expect(confirm).toHaveAttribute('aria-busy', 'true');
        await page.keyboard.press('Escape');
        await expect(dialog).toBeVisible();

        const answer = () =>
          page
            .locator('button', { hasText: 'Answer write' })
            .dispatchEvent('click');
        await answer();
        await expect(dialog).toHaveCount(0);
        const restore = page.getByRole('button', {
          name: 'Restore',
          exact: true,
        });
        await expect(restore).toBeFocused();

        await page.keyboard.press('Enter');
        if (record === 'company')
          await page
            .getByRole('dialog')
            .filter({
              has: page.getByText('Restore company?', { exact: true }),
            })
            .getByRole('button', { name: 'Restore', exact: true })
            .click();
        await expect(control).toHaveAttribute('aria-busy', 'true');
        await answer();
        await expect(
          page
            .getByLabel(detailsLabel, { exact: true })
            .getByRole('button', { name: 'Archive', exact: true })
        ).toBeEnabled();
      });

      test(`${device} ${record} confirmation keeps keyboard focus after a refused Archive so Enter tries again`, async ({
        page,
      }) => {
        await page.goto(
          `${fixture}?record=${record}&phase=loaded&history=0&admin=1&hold=write`
        );
        await expect(
          page.getByRole('textbox', { name: titleLabel })
        ).toHaveValue(loadedName);
        const control = page.locator('[data-crm-visibility-record]');
        const noun = record === 'company' ? 'company' : 'person';
        await page
          .getByLabel(detailsLabel, { exact: true })
          .getByRole('button', { name: 'Archive', exact: true })
          .focus();
        await page.keyboard.press('Enter');
        const dialog = page
          .getByRole('dialog')
          .filter({ has: page.getByText(`Archive ${noun}?`, { exact: true }) });
        const confirm = dialog.getByRole('button', {
          name: 'Archive',
          exact: true,
        });
        if (device === 'phone') {
          await expect(dialog).toBeFocused();
          await confirm.focus();
        } else {
          await expect(
            dialog.getByRole('button', { name: 'Cancel', exact: true })
          ).toBeFocused();
          await page.keyboard.press('Tab');
        }
        await expect(confirm).toBeFocused();
        await page.keyboard.press('Enter');
        await expect(control).toHaveAttribute('aria-busy', 'true');
        // The sheet takes focus from its disabled button before a server answers.
        if (device === 'phone') await expect(dialog).toBeFocused();

        await page
          .locator('button', { hasText: 'Refuse write' })
          .dispatchEvent('click');
        await expect(dialog.getByRole('alert')).toBeVisible();
        await expect(confirm).toBeEnabled();
        await expect(confirm).toBeFocused();

        await page.keyboard.press('Enter');
        await expect(control).toHaveAttribute('aria-busy', 'true');
        await page
          .locator('button', { hasText: 'Answer write' })
          .dispatchEvent('click');
        await expect(dialog).toHaveCount(0);
        await expect(
          page.getByRole('button', { name: 'Restore', exact: true })
        ).toBeFocused();
      });
    });
  }

  const reads = async (page: Page) =>
    Number(await page.getByTestId('read-count').textContent());

  for (const device of ['phone', 'desktop'] as const) {
    test.describe(`${device} ${record} left open while it becomes unavailable`, () => {
      if (device === 'desktop')
        test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

      test(`${device} ${record} page turns unavailable once its Recent emails fails after access is lost, and Try again recovers`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);
        const before = await reads(page);

        await page.getByRole('button', { name: 'Lose access' }).click();
        await page.getByRole('button', { name: 'Fail emails' }).click();
        const alert = page.getByRole('alert');
        await expect(alert).toContainText(message);
        await expect(title).toHaveCount(0);
        expect(await reads(page)).toBe(before + 1);

        await page
          .getByRole('button', { name: 'Allow retry recovery' })
          .click();
        await alert.getByRole('button', { name: 'Try again' }).click();
        await expect(title).toHaveValue(loadedName);
      });

      test(`${device} ${record} page reads its record once when Recent emails fails but the record still reads`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);
        const before = await reads(page);

        await page.getByRole('button', { name: 'Fail emails' }).click();
        await expect.poll(() => reads(page)).toBe(before + 1);
        await page.getByRole('button', { name: 'Switch to tasks' }).click();
        await page.getByRole('button', { name: 'Switch to overview' }).click();
        await expect(title).toHaveValue(loadedName);
        await expect(page.getByText(message)).toHaveCount(0);
        expect(await reads(page)).toBe(before + 1);
      });

      const lists =
        device === 'desktop'
          ? (['emails', 'references'] as const)
          : record === 'company'
            ? ([
                'emails',
                'team',
                'files',
                'tasks',
                'projects',
                'calls',
              ] as const)
            : (['emails', 'files', 'tasks', 'projects', 'calls'] as const);
      for (const list of lists) {
        test(`${device} ${record} page turns unavailable once its ${list} list fails after access is lost`, async ({
          page,
        }) => {
          await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
          await expect(
            page.getByRole('textbox', { name: titleLabel })
          ).toHaveValue(loadedName);
          if (list === 'references')
            await page
              .getByRole('button', { name: 'References', exact: true })
              .click();
          else
            await page
              .getByRole('button', { name: `Switch to ${list}` })
              .click();
          const before = await reads(page);

          await page.getByRole('button', { name: 'Lose access' }).click();
          await page.getByRole('button', { name: `Fail ${list}` }).click();
          await expect(page.getByRole('alert')).toContainText(message);
          expect(await reads(page)).toBe(before + 1);
        });
      }

      test(`${device} ${record} Files tab keeps the record and its Try again when the list fails but the record still reads`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        await expect(
          page.getByRole('textbox', { name: titleLabel })
        ).toHaveValue(loadedName);
        await page.getByRole('button', { name: 'Switch to files' }).click();
        const before = await reads(page);

        await page.getByRole('button', { name: 'Fail files' }).click();
        await expect.poll(() => reads(page)).toBe(before + 1);
        await expect(page.getByText("Couldn't load this list.")).toBeVisible();
        await expect(
          page.getByRole('button', { name: 'Try again', exact: true })
        ).toBeVisible();
        await expect(page.getByText(message)).toHaveCount(0);
        expect(await reads(page)).toBe(before + 1);
      });

      test(`${device} ${record} Files tab that failed while the record still read turns unavailable on Try again after access is lost`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        await expect(
          page.getByRole('textbox', { name: titleLabel })
        ).toHaveValue(loadedName);
        await page.getByRole('button', { name: 'Switch to files' }).click();
        const before = await reads(page);
        await page.getByRole('button', { name: 'Fail files' }).click();
        await expect.poll(() => reads(page)).toBe(before + 1);

        await page.getByRole('button', { name: 'Lose access' }).click();
        await page
          .getByRole('button', { name: 'Try again', exact: true })
          .click();
        await expect(page.getByRole('alert')).toContainText(message);
        expect(await reads(page)).toBe(before + 2);
      });

      test(`${device} ${record} page reads its record again when reopened over a cached copy`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        await expect(
          page.getByRole('textbox', { name: titleLabel })
        ).toHaveValue(loadedName);

        await page.getByRole('button', { name: 'Lose access' }).click();
        await page.getByRole('button', { name: 'Reopen record' }).click();
        await expect(page.getByRole('alert')).toContainText(message);
      });

      test(`${device} ${record} page reads its record again each time its split comes forward`, async ({
        page,
      }) => {
        await page.goto(
          `${fixture}?record=${record}&phase=loaded&history=0&split=1`
        );
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);
        const before = await reads(page);
        const otherSplit = page.getByRole('button', {
          name: 'Focus another split',
        });
        const recordSplit = page.getByRole('button', {
          name: 'Focus record split',
        });

        await otherSplit.click();
        await recordSplit.click();
        await expect.poll(() => reads(page)).toBe(before + 1);
        await expect(title).toHaveValue(loadedName);

        await page.getByRole('button', { name: 'Lose access' }).click();
        await otherSplit.click();
        expect(await reads(page)).toBe(before + 1);
        await expect(title).toHaveValue(loadedName);
        await recordSplit.click();
        await expect(page.getByRole('alert')).toContainText(message);
        expect(await reads(page)).toBe(before + 2);
      });

      test(`${device} ${record} page stays in place while a teammate makes another record private`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);
        await title.evaluate((element) =>
          Object.assign(window, { keptTitle: element })
        );
        const before = await reads(page);
        const settled = page.getByTestId('refetch-settled');
        const frames = Number(await settled.textContent());

        await page
          .getByRole('button', { name: 'Teammate hides another record' })
          .dispatchEvent('click');
        await expect(settled).toHaveText(`${frames + 1}`);

        expect(await reads(page)).toBe(before);
        await expect(title).toHaveValue(loadedName);
        expect(
          await page.evaluate(
            () =>
              (window as unknown as { keptTitle: Element }).keptTitle
                .isConnected
          )
        ).toBe(true);
      });

      test(`${device} ${record} page left open turns unavailable in place when a teammate makes it private`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);

        await page
          .getByRole('button', { name: 'Teammate hides this record' })
          .dispatchEvent('click');
        await expect(page.getByRole('alert')).toContainText(message);
        await expect(title).toHaveCount(0);
      });

      test(`${device} ${record} page a teammate made private while it was closed opens unavailable without its old copy`, async ({
        page,
      }) => {
        await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
        const title = page.getByRole('textbox', { name: titleLabel });
        await expect(title).toHaveValue(loadedName);
        const toggle = page.getByRole('button', {
          name: 'Close or open record',
        });
        await toggle.dispatchEvent('click');
        await expect(title).toHaveCount(0);
        const settled = page.getByTestId('refetch-settled');
        const frames = Number(await settled.textContent());
        const before = await reads(page);
        await page
          .getByRole('button', { name: 'Teammate hides this record' })
          .dispatchEvent('click');
        await expect(settled).toHaveText(`${frames + 1}`);
        expect(await reads(page)).toBe(before);
        await page
          .getByRole('button', { name: 'Hold reads' })
          .dispatchEvent('click');

        await toggle.dispatchEvent('click');
        await expect.poll(() => reads(page)).toBe(before + 1);
        await expect(title).toHaveCount(0);
        await page.getByRole('button', { name: 'Fail read' }).click();
        await expect(page.getByRole('alert')).toContainText(message);
        await expect(title).toHaveCount(0);
      });
    });
  }

  test(`phone ${record} unavailable state uses Go back when split history exists`, async ({
    page,
  }) => {
    await page.goto(`${fixture}?record=${record}&phase=error&history=1`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);

    const alert = page.getByRole('alert');
    await expect(alert).toBeVisible();
    await expect(alert).toContainText(message);

    await alert.getByRole('button', { name: 'Go back' }).click();
    await expect(page.getByTestId('back-log')).toHaveText('goBack');
  });

  test.describe(`desktop ${record}`, () => {
    test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

    test(`desktop ${record} Last interacted line opens no tooltip on hover`, async ({
      page,
    }) => {
      await page.clock.install({ time: new Date('2026-12-10T12:00:00Z') });
      await page.goto(`${fixture}?record=${record}&phase=loaded&history=0`);
      await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
        loadedName
      );

      await page.getByText('Last interacted Dec 8', { exact: true }).hover();
      await page.clock.runFor(1000);
      await expect(page.getByRole('tooltip')).toHaveCount(0);
    });

    test(`desktop ${record} Share returns focus to its button when the dialog is cancelled`, async ({
      page,
    }) => {
      await page.goto(
        `${fixture}?record=${record}&phase=loaded&history=0&share=1`
      );
      await expect(page.getByRole('textbox', { name: titleLabel })).toHaveValue(
        loadedName
      );

      const share = page.getByRole('button', { name: 'Share', exact: true });
      await share.focus();
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog');
      await expect(dialog).toBeVisible();

      await dialog.getByRole('button', { name: 'Cancel' }).click();
      await expect(dialog).toHaveCount(0);
      await expect(share).toBeFocused();
    });

    test(`desktop ${record} Emails tab opens threads from the keyboard`, async ({
      page,
    }) => {
      await page.goto(
        `${fixture}?record=${record}&phase=loaded&history=0&split=1&touch=0&emails=threads`
      );
      await page.getByRole('button', { name: 'Switch to emails' }).click();
      const emails = page.getByRole('region', { name: 'Emails' });
      const grid = emails.getByRole('grid', { name: 'Emails' });
      const row = (subject: string) => grid.getByRole('row', { name: subject });
      const expectCurrent = async (subject: string) => {
        await expect(grid).toBeFocused();
        await expect(grid).toHaveAttribute(
          'aria-activedescendant',
          (await row(subject).getAttribute('id')) ?? ''
        );
        await expect(row(subject).locator('.bg-list-highlighted')).toHaveCount(
          1
        );
        await expect(grid.locator('.bg-list-highlighted')).toHaveCount(1);
      };
      const opened = page.getByTestId('open-log');
      await expect(row('Kickoff agenda')).toBeVisible();

      const search = emails.getByRole('searchbox', { name: 'Search emails' });
      await search.focus();
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Space');
      await page.keyboard.press('Enter');
      await expect(search).toBeFocused();
      await expect(opened).toHaveText('');
      await search.fill('');
      await page.keyboard.press('Tab');
      await expect(emails.getByRole('radio', { name: 'All' })).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(emails.getByRole('radio', { name: 'Team' })).toBeFocused();
      await page.keyboard.press('Tab');
      await expectCurrent('Kickoff agenda');

      await page.keyboard.press('ArrowDown');
      await expectCurrent('Pricing follow-up');
      await page.keyboard.press('End');
      await expectCurrent('Contract draft');
      await page.keyboard.press('ArrowDown');
      await expectCurrent('Contract draft');
      await page.keyboard.press('Home');
      await expectCurrent('Kickoff agenda');
      await page.keyboard.press('ArrowUp');
      await expectCurrent('Kickoff agenda');

      await page.keyboard.press('Enter');
      await expect(opened).toHaveText('thread-1:same-split');
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Shift+Enter');
      await expect(opened).toHaveText('thread-1:same-split|thread-2:new-split');
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Space');
      await expect(opened).toHaveText(
        'thread-1:same-split|thread-2:new-split|thread-3:same-split'
      );

      await page.keyboard.press('Tab');
      const inRow = grid.locator(':focus');
      await expect(inRow).toHaveCount(1);
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Home');
      await expect(inRow).toHaveCount(1);
      await page.keyboard.press('Shift+Tab');
      await expectCurrent('Contract draft');

      await page.keyboard.press('Shift+Tab');
      await expect(grid).not.toBeFocused();
      await page.keyboard.press('Tab');
      await expectCurrent('Contract draft');

      await row('Kickoff agenda').click();
      await expect(opened).toHaveText(
        'thread-1:same-split|thread-2:new-split|thread-3:same-split|thread-1:same-split'
      );
      await row('Pricing follow-up').click({ modifiers: ['Shift'] });
      await expect(opened).toHaveText(
        'thread-1:same-split|thread-2:new-split|thread-3:same-split|thread-1:same-split|thread-2:new-split'
      );
    });
  });
}

test.describe('desktop record without CRM access', () => {
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

  test('desktop record without CRM access opens with focus on Back to view, and Escape goes back', async ({
    page,
  }) => {
    await page.goto(`${fixture}?access=denied`);
    await expect(
      page.getByRole('heading', { name: "You don't have access to CRM" })
    ).toBeVisible();

    const back = page.getByRole('button', { name: 'Back to view' });
    await expect(back).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('back-log')).toHaveText('close');
  });

  test('desktop record without CRM access goes back with Enter or a click on Back to view', async ({
    page,
  }) => {
    await page.goto(`${fixture}?access=denied`);
    const back = page.getByRole('button', { name: 'Back to view' });
    await expect(back).toBeFocused();

    await page.keyboard.press('Enter');
    await expect(page.getByTestId('back-log')).toHaveText('close');
    await back.click();
    await expect(page.getByTestId('back-log')).toHaveText('close|close');
  });

  test('desktop record without CRM access in a background split leaves focus where it is', async ({
    page,
  }) => {
    await page.goto(`${fixture}?access=denied&split=background`);
    const back = page.getByRole('button', { name: 'Back to view' });
    await expect(back).toBeVisible();
    await expect(back).not.toBeFocused();
  });
});

test('phone company Domains sheet holds focus itself, so its field raises no keyboard', async ({
  page,
}) => {
  await page.goto(`${fixture}?record=company&phase=loaded&history=0`);
  await expect(page.getByRole('textbox', { name: 'Company name' })).toHaveValue(
    'Example Co'
  );

  await page
    .getByLabel('Company details', { exact: true })
    .getByRole('button', { name: 'Domain: example.test' })
    .tap();
  const sheet = page.getByRole('dialog', { name: 'Domains' });
  const field = sheet.getByRole('textbox', { name: 'Domain' });
  await expect(field).toBeVisible();
  await expect(sheet).toBeFocused();
  await expect(field).not.toBeFocused();
});
