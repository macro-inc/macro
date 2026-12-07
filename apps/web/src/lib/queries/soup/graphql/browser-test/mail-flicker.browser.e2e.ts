import { writeFile } from 'node:fs/promises';
import { expect, test } from '@playwright/test';
import type { SoupQueryVariables } from '../../../../service-clients/service-storage/graphql/generated/graphql';
import { CACHED_IDS, id, response, SERVER_IDS, STALE_IDS } from './fixtures';

test.afterEach(async ({ page }, testInfo) => {
  if (testInfo.status === testInfo.expectedStatus || page.isClosed()) return;
  const state = await page.evaluate(() => window.mailFlicker?.stopRecording());
  await testInfo.attach('cache-and-rows', {
    body: JSON.stringify(state, null, 2),
    contentType: 'application/json',
  });
});

function heldResponse() {
  return {
    requested: Promise.withResolvers<void>(),
    release: Promise.withResolvers<void>(),
  };
}

for (const direction of ['first-mount', 'server-to-local'] as const) {
  test(`a restored email stays visible through the ${direction} handoff`, async ({
    page,
  }, testInfo) => {
    const network = heldResponse();
    const returned = [20, 18, 16, 8];
    await page.route('**/__mail-flicker/graphql', async (route) => {
      network.requested.resolve();
      await network.release.promise;
      await route.fulfill({
        json: {
          data: response(direction === 'first-mount' ? SERVER_IDS : returned),
        },
      });
    });
    const parameters =
      direction === 'first-mount' ? 'restore=18' : 'seed=server';
    await page.goto(`/?scope=restore-${crypto.randomUUID()}&${parameters}`);
    await network.requested.promise;
    const rows = page.locator('[data-thread-id]');
    const restored = page.locator(`[data-thread-id="${id(18)}"]`);
    const list = page.locator('#mail-list');
    if (direction === 'first-mount') {
      await expect(rows).toHaveCount(CACHED_IDS.length);
      await expect(restored).toBeVisible();
    } else {
      await page.evaluate(() => window.mailFlicker.releaseLocalReads());
      await expect(list).toHaveAttribute('data-source', 'local');
      await expect(rows).toHaveCount(SERVER_IDS.length);
      await page.evaluate(() => {
        window.mailFlicker.holdLocalReads();
        window.mailFlicker.startRestore(18);
      });
    }
    await page.evaluate(() => window.mailFlicker.startRecording());
    network.release.resolve();
    await expect(restored).toBeVisible();
    await expect(rows).toHaveCount(returned.length);
    // The HTTP page is durably written while the local through-read is held.
    // The row must survive that handoff, not only appear in the HTTP render.
    await expect(list).toHaveAttribute('data-pending-writes', '0');
    await expect(list).toHaveAttribute('data-source', 'network');
    const handoff = await page.evaluate(() =>
      window.mailFlicker.captureRecording()
    );
    const firstReturned = handoff.timeline.findIndex((state) =>
      state.ids.includes(id(18))
    );
    expect(firstReturned).toBeGreaterThanOrEqual(0);
    expect(
      handoff.timeline
        .slice(firstReturned)
        .every((state) => state.ids.includes(id(18)))
    ).toBe(true);
    await page.screenshot({ path: testInfo.outputPath(`${direction}.png`) });
    await page.evaluate(() => window.mailFlicker.releaseLocalReads());
    await expect(list).toHaveAttribute('data-cache-maintained', 'true');
    // A completed current-baseline evaluation still decides membership.
    const expected = (direction === 'first-mount' ? SERVER_IDS : returned).map(
      id
    );
    await expect(rows).toHaveCount(expected.length);
    expect(
      await rows.evaluateAll((elements) =>
        elements.map((element) => element.getAttribute('data-thread-id'))
      )
    ).toEqual(expected);
    const settled = await page.evaluate(() =>
      window.mailFlicker.stopRecording()
    );
    if (direction === 'server-to-local') {
      const firstReturned = settled.timeline.findIndex((state) =>
        state.ids.includes(id(18))
      );
      expect(firstReturned).toBeGreaterThanOrEqual(0);
      expect(
        settled.timeline
          .slice(firstReturned)
          .every((state) => state.ids.includes(id(18)))
      ).toBe(true);
    }
    const evidence = testInfo.outputPath('restore-handoff.json');
    await writeFile(evidence, JSON.stringify({ handoff, settled }, null, 2));
    await testInfo.attach('restore-handoff', {
      path: evidence,
      contentType: 'application/json',
    });
    expect(settled.cacheErrors).toEqual([]);
  });
}

for (const result of ['emails', 'empty'] as const) {
  test(`a cold Noise tab stays loading until its first server result: ${result}`, async ({
    page,
  }) => {
    const network = heldResponse();
    await page.route('**/__mail-flicker/graphql', async (route) => {
      const request: { variables: SoupQueryVariables } = route
        .request()
        .postDataJSON();
      const initial = request.variables.input.initial;
      const noise =
        initial?.filters?.emailFilter?.tree?.literal?.importance === false;
      if (!noise) {
        await route.fulfill({ json: { data: response([]) } });
        return;
      }
      network.requested.resolve();
      await network.release.promise;
      await route.fulfill({
        json: { data: response(result === 'emails' ? SERVER_IDS : []) },
      });
    });
    await page.goto(
      `/?scope=cold-noise-${crypto.randomUUID()}&seed=false&tab=signal`
    );
    await page.evaluate(() => window.mailFlicker.releaseLocalReads());
    const list = page.locator('#mail-list');
    const rows = page.locator('[data-thread-id]');
    await expect(list).toHaveAttribute('data-source', 'network');
    await expect(list).toHaveAttribute('aria-busy', 'false');
    await page.getByRole('button', { name: 'Noise', exact: true }).click();
    await network.requested.promise;
    await page.evaluate(() => window.mailFlicker.releaseLocalReads());
    // The real worker has finished its empty local query, while HTTP is still
    // held. That is incomplete mailbox coverage, not a confirmed empty tab.
    await expect(list).toHaveAttribute('data-source', 'local');
    await expect(rows).toHaveCount(0);
    await expect(list).toHaveAttribute('aria-busy', 'true');
    network.release.resolve();
    await expect(list).toHaveAttribute('data-source', 'network');
    await expect(list).toHaveAttribute('aria-busy', 'false');
    await expect(rows).toHaveCount(result === 'emails' ? SERVER_IDS.length : 0);
    expect(
      await page.evaluate(() => window.mailFlicker.stopRecording().cacheErrors)
    ).toEqual([]);
  });
}

test('Noise never reintroduces repaired stale threads between cached and network renders', async ({
  page,
}, testInfo) => {
  const scope = `mail-flicker-${crypto.randomUUID()}`;
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  let network = heldResponse();
  let noiseRequests = 0;
  await page.route('**/__mail-flicker/graphql', async (route) => {
    const request: { variables: SoupQueryVariables } = route
      .request()
      .postDataJSON();
    const initial = request.variables.input.initial;
    const noise =
      initial?.emailView === 'INBOX' &&
      initial.filters?.emailFilter?.tree?.literal?.importance === false;
    if (noise) {
      noiseRequests += 1;
      const current = network;
      current.requested.resolve();
      await current.release.promise;
    }
    await route.fulfill({ json: { data: response(noise ? SERVER_IDS : []) } });
  });
  await page.goto(`/?scope=${scope}`);
  const rows = page.locator('[data-thread-id]');
  const list = page.locator('#mail-list');
  const expected = SERVER_IDS.map(id);

  // Positive control: on an unrepaired first visit, the observer must see the
  // stale local rows and their removal. This proves it can detect the flash.
  await network.requested.promise;
  await expect(rows).toHaveCount(CACHED_IDS.length);
  await page.evaluate(() => window.mailFlicker.startRecording());
  await page.evaluate(() => window.mailFlicker.releaseLocalReads());
  await expect(list).toHaveAttribute('data-source', 'local');
  await expect(list).toHaveAttribute('aria-busy', 'false');
  network.release.resolve();
  await expect(list).toHaveAttribute('data-source', 'network');
  await expect(rows).toHaveCount(SERVER_IDS.length);
  const initial = await page.evaluate(() => window.mailFlicker.stopRecording());
  expect(
    initial.timeline.some((snapshot) =>
      STALE_IDS.every((n) => snapshot.ids.includes(id(n)))
    )
  ).toBe(true);
  expect(initial.timeline.at(-1)?.ids).toEqual(expected);

  const visits = [];
  for (const visit of ['first-return', 'second-return', 'opfs-reload']) {
    network = heldResponse();
    if (visit === 'opfs-reload') {
      await page.goto('about:blank');
      await page.goto(`/?scope=${scope}&seed=false`);
    } else {
      await page.getByRole('button', { name: 'Drafts', exact: true }).click();
      await expect(list).toHaveAttribute('data-tab', 'drafts');
      await expect(list).toHaveAttribute('data-source', 'network');
      await page.getByRole('button', { name: 'Inbox', exact: true }).click();
      await expect(list).toHaveAttribute('data-tab', 'signal');
      await expect(list).toHaveAttribute('data-source', 'network');
      await page.getByRole('button', { name: 'Noise', exact: true }).click();
    }
    await network.requested.promise;
    // First show the persisted server baseline. Then allow the real local
    // evaluation, while HTTP is still held. No fixed delay or frame sampling.
    await expect(rows).toHaveText(['Thread 20', 'Thread 16', 'Thread 8']);
    await page.evaluate(() => window.mailFlicker.startRecording());
    await page.evaluate(() => window.mailFlicker.releaseLocalReads());
    await expect(list).toHaveAttribute('data-source', 'local');
    const localIds = await rows.evaluateAll((elements) =>
      elements.map((element) => element.getAttribute('data-thread-id'))
    );
    network.release.resolve();
    await expect(list).toHaveAttribute('data-source', 'network');
    const observation = await page.evaluate(() =>
      window.mailFlicker.stopRecording()
    );
    visits.push({ visit, localIds, ...observation });
  }
  const evidence = testInfo.outputPath('rendered-row-transitions.json');
  await writeFile(evidence, JSON.stringify({ initial, visits }, null, 2));
  await testInfo.attach('rendered-row-transitions', {
    path: evidence,
    contentType: 'application/json',
  });
  expect(errors).toEqual([]);
  expect(noiseRequests).toBe(4);
  for (const observation of visits) {
    expect(observation.cacheErrors).toEqual([]);
    // Assert every recorded DOM state, not just an eventually correct list.
    // Without the Rust repair this is [server, server+stale, server].
    expect(
      observation.timeline.map((snapshot) => snapshot.ids),
      JSON.stringify(observation, null, 2)
    ).toEqual([expected]);
    expect(observation.localIds).toEqual(expected);
  }
});
