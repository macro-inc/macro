import { expect, type Page, test } from '@playwright/test';

const video = (page: Page) => page.locator('video');

const playbackState = (page: Page) =>
  video(page).evaluate((element: HTMLVideoElement) => ({
    time: element.currentTime,
    paused: element.paused,
  }));

/** The clip is loaded and held on its first frames. */
async function openPaused(page: Page, query = '') {
  await page.goto(`/?${query}`);
  await expect(page.getByTestId('video-frame')).toBeVisible();
  await video(page).evaluate((element: HTMLVideoElement) => {
    element.pause();
    element.currentTime = 2;
  });
  await expect.poll(async () => (await playbackState(page)).time).toBe(2);
}

/** Drags across part of the frame, from and to fractions of its size. */
async function dragOnFrame(
  page: Page,
  from: [number, number],
  to: [number, number]
) {
  const box = await page.getByTestId('video-frame').boundingBox();
  if (!box) throw new Error('The frame is not on screen');

  await page.mouse.move(
    box.x + box.width * from[0],
    box.y + box.height * from[1]
  );
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * to[0], box.y + box.height * to[1], {
    steps: 4,
  });
  await page.mouse.up();
}

const threads = (page: Page) =>
  page.evaluate(() => window.videoFixture.threads());

/** The app's composer at the bottom of the comments panel. */
const composer = (page: Page) =>
  page.getByTestId('video-comments-panel').locator('[contenteditable="true"]');

/** Writes a comment in the composer and sends it with Enter. */
async function post(page: Page, text: string) {
  await composer(page).click();
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

// The fixture runs over comments kept in memory; no hosted data is read or
// written, and the app's own queries are answered as signed out.
test.beforeEach(async ({ page }) => {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === '127.0.0.1') await route.continue();
    else
      await route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: '{"responses":[]}',
      });
  });
  await page.routeWebSocket(/^(?!ws:\/\/127\.0\.0\.1)/, (socket) =>
    socket.close()
  );
});

test.describe('desktop', () => {
  test.skip(({ isMobile }) => isMobile, 'The desktop view');

  test('a timeline mark goes to its comment and shows its region', async ({
    page,
  }) => {
    await openPaused(page, 'seed');

    // Four comments at a moment, two of them too close to mark apart.
    const markers = page.getByTestId('video-timeline-marker');
    await expect(markers).toHaveCount(3);
    await expect(markers.nth(1)).toHaveText('2');
    await expect(page.getByTestId('video-region')).toHaveCount(0);

    await markers.first().click();

    await expect.poll(async () => (await playbackState(page)).time).toBe(4);
    expect((await playbackState(page)).paused).toBe(true);
    await expect(
      page.locator('[data-testid="video-comment"][data-open="true"]')
    ).toContainText('The logo is cut off');
    await expect(page.getByTestId('video-region')).toHaveCount(1);
  });

  test('a region fades in before its moment and out after it', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    const region = page.getByTestId('video-region');
    const opacity = () =>
      region.evaluate((element) => Number(getComputedStyle(element).opacity));
    const seek = (seconds: number) =>
      video(page).evaluate((element: HTMLVideoElement, to: number) => {
        element.currentTime = to;
      }, seconds);

    // The comment with a region is at 4s; the clip is held at 2s.
    await expect(region).toHaveCount(0);

    await seek(3);
    await expect(region).toHaveCount(1);
    await expect.poll(opacity).toBeCloseTo(0.5, 1);

    await seek(4);
    await expect.poll(opacity).toBe(1);

    await seek(5.5);
    await expect.poll(opacity).toBeCloseTo(0.25, 1);

    await seek(6);
    await expect(region).toHaveCount(0);
  });

  test('a comment sits at the moment playback is paused on', async ({
    page,
  }) => {
    await openPaused(page);
    await expect(page.getByTestId('video-comments-empty')).toBeVisible();
    await expect(page.getByTestId('video-draft-moment')).toHaveText('At 0:02');

    await post(page, 'Tighten this cut');

    expect(await threads(page)).toMatchObject([
      { text: 'Tighten this cut', anchor: { timeMs: 2000, region: null } },
    ]);
    await expect(page.getByTestId('video-comment-time')).toHaveText('0:02');
    await expect(page.getByTestId('video-timeline-marker')).toHaveCount(1);
  });

  test('a drag on a paused frame marks the region a comment is about', async ({
    page,
  }) => {
    await openPaused(page);

    await dragOnFrame(page, [0.25, 0.25], [0.75, 0.5]);

    await expect(page.getByTestId('video-draft-region')).toHaveText(
      'Region marked'
    );
    await expect(page.getByTestId('video-region')).toHaveCount(1);

    await post(page, 'This corner');

    const [thread] = await threads(page);
    expect(thread?.anchor?.timeMs).toBe(2000);
    expect(thread?.anchor?.region?.x).toBeCloseTo(0.25, 2);
    expect(thread?.anchor?.region?.y).toBeCloseTo(0.25, 2);
    expect(thread?.anchor?.region?.width).toBeCloseTo(0.5, 2);
    expect(thread?.anchor?.region?.height).toBeCloseTo(0.25, 2);

    // The posted thread is open, so its region stays on the frame.
    await expect(page.getByTestId('video-region')).toHaveCount(1);
    await expect(page.getByTestId('video-draft-region')).toHaveText(
      'Mark a region'
    );
  });

  test('a click on the frame plays and pauses instead of drawing', async ({
    page,
  }) => {
    await openPaused(page);

    await page.getByTestId('video-frame').click();
    await expect
      .poll(async () => (await playbackState(page)).paused)
      .toBe(false);

    await page.getByTestId('video-frame').click();
    await expect
      .poll(async () => (await playbackState(page)).paused)
      .toBe(true);
    await expect(page.getByTestId('video-region')).toHaveCount(0);
  });

  test('stepping a frame while playing starts from the frame on screen', async ({
    page,
  }) => {
    await page.goto('/?seed');
    await expect
      .poll(async () => (await playbackState(page)).time)
      .toBeGreaterThan(1);

    await page.getByRole('button', { name: 'Next frame' }).click();

    // Paused within a frame of where it was, never back at an older tick.
    const stopped = await playbackState(page);
    expect(stopped.paused).toBe(true);
    const settled = await video(page).evaluate(
      (element: HTMLVideoElement) => element.currentTime
    );
    expect(settled).toBeGreaterThanOrEqual(stopped.time - 0.001);
  });

  test('opening a thread from the timeline shows hidden comments again', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    await page.getByTestId('video-comments-toggle').click();
    await expect(page.getByTestId('video-comments-panel')).toBeHidden();

    await page.getByTestId('video-timeline-marker').first().click();

    await expect(page.getByTestId('video-comments-panel')).toBeVisible();
    await expect(
      page.locator('[data-testid="video-comment"][data-open="true"]')
    ).toContainText('The logo is cut off');
  });

  test('the header shows and hides comments, as the player does', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    const header = page.getByTestId('video-comments-header-toggle');
    const player = page.getByTestId('video-comments-toggle');
    await expect(header).toHaveAttribute('aria-pressed', 'true');
    await expect(header).toContainText('Comments');

    await header.click();

    await expect(page.getByTestId('video-comments-panel')).toBeHidden();
    await expect(header).toHaveAttribute('aria-pressed', 'false');
    await expect(player).toHaveAttribute('aria-pressed', 'false');

    await player.click();

    await expect(page.getByTestId('video-comments-panel')).toBeVisible();
    await expect(header).toHaveAttribute('aria-pressed', 'true');
  });

  test('a region on the frame opens its thread from the keyboard', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    await video(page).evaluate((element: HTMLVideoElement) => {
      element.currentTime = 4.5;
    });
    const region = page.getByRole('button', {
      name: 'Open the comment on this region',
    });
    await expect(region).toBeVisible();

    await region.focus();
    await page.keyboard.press('Enter');

    await expect(
      page.locator('[data-testid="video-comment"][data-open="true"]')
    ).toContainText('The logo is cut off');
  });

  test('the volume level sets how loud the video plays', async ({ page }) => {
    await openPaused(page);
    const level = page
      .getByTestId('video-volume')
      .getByRole('slider', { name: 'Volume' });
    await expect(level).toHaveAttribute('aria-valuenow', '1');

    await level.focus();
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');

    await expect
      .poll(() =>
        video(page).evaluate((element: HTMLVideoElement) => element.volume)
      )
      .toBeCloseTo(0.9, 2);
  });

  test('a comment on the whole video carries no moment', async ({ page }) => {
    await openPaused(page);

    await page.getByTestId('video-draft-moment').click();
    await expect(page.getByTestId('video-draft-moment')).toHaveText(
      'Whole video'
    );
    await post(page, 'Lovely work');

    expect(await threads(page)).toMatchObject([
      { text: 'Lovely work', anchor: null },
    ]);
    await expect(page.getByTestId('video-comment')).toContainText(
      'Whole video'
    );
    await expect(page.getByTestId('video-timeline-marker')).toHaveCount(0);
  });

  test('resolving moves a thread and its mark out of the open list', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    await expect(page.getByTestId('video-comment')).toHaveCount(5);

    await page.getByTestId('video-comment-resolve').first().click();

    await expect(page.getByTestId('video-comment')).toHaveCount(4);
    await expect(page.getByTestId('video-timeline-marker')).toHaveCount(2);

    await page
      .getByTestId('video-comments-panel')
      .getByText('Resolved', { exact: true })
      .click();
    await expect(page.getByTestId('video-comment')).toHaveCount(1);
    await expect(page.getByTestId('video-comment')).toContainText(
      'The logo is cut off'
    );
  });

  test('a followed comment link opens its thread at its moment', async ({
    page,
  }) => {
    await openPaused(page, 'seed');
    const [, second] = await threads(page);
    if (!second) throw new Error('The fixture has no second thread');

    await page.evaluate((id) => window.videoFixture.follow(id), second.id);

    await expect.poll(async () => (await playbackState(page)).time).toBe(9.5);
    await expect(
      page.locator('[data-testid="video-comment"][data-open="true"]')
    ).toContainText('Hold this shot');
  });

  test('typing a comment holds the frame it is about', async ({ page }) => {
    await page.goto('/');
    await expect
      .poll(async () => (await playbackState(page)).paused)
      .toBe(false);

    await composer(page).click();
    await page.keyboard.type('Wait');

    expect((await playbackState(page)).paused).toBe(true);
  });

  test('the keyboard plays, pauses, and steps frames from the player', async ({
    page,
  }) => {
    await openPaused(page);
    await page.getByTestId('video-player').focus();

    await page.keyboard.press('.');
    await expect
      .poll(async () => (await playbackState(page)).time)
      .toBeCloseTo(2 + 1 / 30, 3);

    await page.keyboard.press('Space');
    await expect
      .poll(async () => (await playbackState(page)).paused)
      .toBe(false);
  });

  test('a viewer who may not comment reads without the tools to write', async ({
    page,
  }) => {
    await openPaused(page, 'seed&readonly');

    await expect(page.getByTestId('video-comment')).toHaveCount(5);
    await expect(composer(page)).toHaveCount(0);
    await expect(page.getByTestId('video-comment-resolve')).toHaveCount(0);

    await dragOnFrame(page, [0.25, 0.25], [0.75, 0.5]);
    await expect(page.getByTestId('video-region')).toHaveCount(0);
  });

  test('a narrow pane stacks the comments under the player', async ({
    page,
  }) => {
    await openPaused(page, 'seed&width=600px');

    const player = await page.getByTestId('video-player').boundingBox();
    const panel = await page.getByTestId('video-comments-panel').boundingBox();
    if (!player || !panel) throw new Error('The review is not on screen');

    expect(panel.y).toBeGreaterThanOrEqual(player.y + player.height - 1);
    expect(panel.width).toBeCloseTo(player.width, 0);
  });

  test('an unplayable format says so', async ({ page }) => {
    await page.goto('/?unsupported');

    await expect(page.getByRole('status')).toContainText(
      'This video format can’t be played here'
    );
  });
});

test.describe('phone', () => {
  test.skip(({ isMobile }) => !isMobile, 'The touch view');

  test('the comments sit under the player and a region needs the tool', async ({
    page,
  }) => {
    await openPaused(page, 'seed');

    const player = await page.getByTestId('video-player').boundingBox();
    const panel = await page.getByTestId('video-comments-panel').boundingBox();
    if (!player || !panel) throw new Error('The review is not on screen');
    expect(panel.y).toBeGreaterThanOrEqual(player.y + player.height - 1);

    // Volume is the device's own keys here, so there is no level to drag.
    await expect(page.getByTestId('video-volume')).toHaveCount(0);

    // A drag on the paused frame is not a region until the tool is chosen.
    await dragOnFrame(page, [0.25, 0.25], [0.75, 0.6]);
    await expect(page.getByTestId('video-draft-region')).toHaveText(
      'Mark a region'
    );

    await page.getByTestId('video-draft-region').tap();
    await expect(page.getByTestId('video-region-hint')).toBeVisible();
    await dragOnFrame(page, [0.25, 0.25], [0.75, 0.6]);

    await expect(page.getByTestId('video-draft-region')).toHaveText(
      'Region marked'
    );
    await expect(page.getByTestId('video-region-hint')).toHaveCount(0);
  });

  test('under a floating header and bottom bar, the player starts below the header and the comment field sits above the bar', async ({
    page,
  }) => {
    await openPaused(page, 'pane');

    const header = await page.getByTestId('fixture-header').boundingBox();
    const bar = await page.getByTestId('fixture-bottom-bar').boundingBox();
    const player = await page.getByTestId('video-player').boundingBox();
    const panel = await page.getByTestId('video-comments-panel').boundingBox();
    if (!header || !bar || !player || !panel)
      throw new Error('The review is not on screen');
    // Clear of the header once: nothing inside pads for it again.
    expect(player.y).toBeCloseTo(header.y + header.height, 0);
    expect(panel.y + panel.height).toBeLessThanOrEqual(bar.y);

    await page
      .getByTestId('video-controls')
      .getByRole('button', { name: 'Play', exact: true })
      .tap();
    await expect
      .poll(async () => (await playbackState(page)).paused)
      .toBe(false);

    await composer(page).tap();
    await page.keyboard.type('Clear of the bar');
    await expect(composer(page)).toContainText('Clear of the bar');
  });
});
