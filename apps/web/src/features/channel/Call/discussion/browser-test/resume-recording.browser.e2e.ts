import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html';
const SHOTS = process.env.RESUME_RECORDING_SCREENSHOT_DIR;

test.beforeEach(async ({ page }) => {
  test.skip(
    process.env.CALL_FULL_HOST !== 'true',
    'Resume recording lives in the real call overlay.'
  );
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const staticResource = [
      'document',
      'script',
      'stylesheet',
      'font',
      'image',
    ].includes(request.resourceType());
    if (
      url.hostname === 'localhost' &&
      staticResource &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      // No service traffic leaves the synthetic call fixture.
      await route.fulfill({ status: 404, json: {} });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
});

async function open(page: Page, query: string) {
  // `CALL_OVERLAY_THEME=light` takes the screenshots in the light theme.
  const theme = process.env.CALL_OVERLAY_THEME ?? 'dark';
  await page.goto(`${PATH}?count=3&chat=off&work=off&theme=${theme}&${query}`);
  // By element, not role: an open consent notice hides `main` from the tree.
  await page.locator('main').waitFor({ state: 'attached', timeout: 60_000 });
  // The fixture's own Refresh discussion button sits over the pill.
  await page.addStyleTag({
    content: 'button.absolute.top-0.left-0.z-50 { visibility: hidden; }',
  });
}

async function shot(page: Page, name: string, project: string) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  // Let sheets, menus and tooltips finish opening.
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${SHOTS}/resume-${name}-${project}.png` });
}

/**
 * The recording pill: the control bar's first button on desktop and tablet,
 * the chip at the top of the call on phones. Each page has only one.
 */
const pill = (page: Page) =>
  page.locator('[data-call-recording-pill], [data-call-recording-indicator]');
const resumePill = (page: Page) =>
  page.getByRole('button', { name: 'Recording stopped, recording options' });
const stopPill = (page: Page) =>
  page.getByRole('button', { name: 'Recording, recording options' });
const moreButton = (page: Page) =>
  page.getByRole('button', { name: 'More', exact: true });
/** Asks to resume from the stopped pill: its menu, or the phone chip's sheet. */
async function requestResume(page: Page, phone: boolean, project?: string) {
  if (phone) {
    await resumePill(page).tap();
    const item = page.locator('[data-call-recording-action="resume"]');
    await expect(item).toBeVisible();
    if (project) await shot(page, 'pill-menu', project);
    await item.tap();
    return;
  }
  await pill(page).click();
  const item = page.getByRole('menuitem', { name: 'Resume recording' });
  await expect(item).toBeVisible();
  if (project) await shot(page, 'pill-menu', project);
  await item.click();
}

/** Asks to stop from the pill: its menu, or the phone chip's sheet. */
async function requestStop(page: Page, phone: boolean) {
  if (phone) {
    await stopPill(page).tap();
    await page.locator('[data-call-recording-action="stop"]').tap();
    return;
  }
  await pill(page).click();
  await page.getByRole('menuitem', { name: 'Stop recording' }).click();
}

/** The owner may resume from the pill: the phone's pill is the action, the bar's opens a menu. */
async function expectResumeInPill(page: Page, phone: boolean) {
  await expect(pill(page)).toHaveText('Recording stopped');
  if (phone) await expect(resumePill(page)).toBeVisible();
  else await expect(pill(page)).toHaveRole('button');
}

/** The owner may stop from the pill again. */
async function expectStopInPill(page: Page, phone: boolean) {
  if (phone) await expect(stopPill(page)).toBeVisible();
  else await expect(pill(page)).toHaveRole('button');
}

const NOTICE = { name: 'This call is recorded and transcribed' };

/** Confirm the owner's resume in its dialog. */
async function confirmResume(page: Page, project?: string) {
  const dialog = page.getByRole('dialog', { name: 'Resume recording?' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(
    'Everyone’s audio and video will be recorded and transcribed again from now on.'
  );
  if (project) await shot(page, 'confirm', project);
  await dialog.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(dialog).toBeHidden();
}

/** The owner, in a call whose recording they stopped. */
async function openStoppedAsOwner(page: Page, query = '') {
  await open(page, `recording=owner&stopped=true&${query}`);
  await expect(pill(page)).toHaveText('Recording stopped', {
    timeout: 30_000,
  });
}

test('resume recording: the owner resumes recording from the stopped pill', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page);
  await expectResumeInPill(page, phone);
  // Phones have no More menu: the pill is their way to resume it.
  if (phone) await expect(moreButton(page)).toHaveCount(0);
  await shot(page, 'pill', project);
  await requestResume(page, phone, project);
  await confirmResume(page, project);

  // It says so briefly, then goes back to the plain Recording pill.
  await expect(pill(page)).toHaveText('Recording resumed');
  await expectStopInPill(page, phone);
  // The closed confirm hands focus back to the pill that opened it.
  if (!phone) await expect(pill(page)).toBeFocused();
  await shot(page, 'pill-after', project);
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording: the owner resumes recording from the More menu', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  test.skip(project === 'phone', 'Phones have no More menu, checked above.');
  await openStoppedAsOwner(page);
  await moreButton(page).click();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toHaveCount(0);
  const item = page.getByRole('menuitem', { name: 'Resume recording' });
  await expect(item).toBeVisible();
  await shot(page, 'menu', project);
  await item.click();
  await confirmResume(page);

  await expect(pill(page)).toHaveText('Recording resumed');
  // The menu closed with the confirm's opening: focus goes back to its button.
  await expect(moreButton(page)).toBeFocused();
  await moreButton(page).click();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: 'Resume recording' })
  ).toHaveCount(0);
});

test('resume recording: the owner stops and resumes recording again and again', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  for (let round = 0; round < 2; round += 1) {
    await requestStop(page, phone);
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Stop recording' })
      .click();
    await expectResumeInPill(page, phone);
    await requestResume(page, phone);
    await confirmResume(page);
    await expect(pill(page)).toHaveText('Recording resumed');
    await expectStopInPill(page, phone);
  }
});

test('resume recording: cancelling the confirm leaves it stopped', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await openStoppedAsOwner(page);
  await requestResume(page, phone);
  const dialog = page.getByRole('dialog', { name: 'Resume recording?' });
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expectResumeInPill(page, phone);
});

test('resume recording: a resume that fails stays stopped and says so', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await openStoppedAsOwner(page, 'recordingResume=fail');
  await requestResume(page, phone);
  await confirmResume(page);
  await expect(
    page.getByText('The recording couldn’t be resumed. Try again.')
  ).toBeVisible();
  await expectResumeInPill(page, phone);
});

test('resume recording: a resume the room heard of that fails leaves the owner on Resume', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page, 'recordingResume=rollback');
  await requestResume(page, phone);
  await confirmResume(page);

  // Everyone heard of the resume, then of the stop that undid it.
  await expect(
    page.getByText('The recording couldn’t be resumed. Try again.')
  ).toBeVisible();
  await expectResumeInPill(page, phone);
  await expect(stopPill(page)).toHaveCount(0);
  await shot(page, 'rollback', project);

  // Try again works from the same pill.
  await requestResume(page, phone);
  await expect(
    page.getByRole('dialog', { name: 'Resume recording?' })
  ).toBeVisible();
});

test('resume recording: the confirm closes at once and the pill says Recording while the server answers', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page, 'recordingLatency=3000');
  await requestResume(page, phone);
  const dialog = page.getByRole('dialog', { name: 'Resume recording?' });
  await expect(dialog).toBeVisible();
  const confirmedAt = Date.now();
  await dialog.getByRole('button', { name: 'Resume', exact: true }).click();

  await expect(dialog).toBeHidden({ timeout: 1_000 });
  await expect(pill(page)).toHaveText('Recording resumed', { timeout: 1_000 });
  expect(Date.now() - confirmedAt).toBeLessThan(2_000);
  await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
  await expect(pill(page)).toBeDisabled();
  await shot(page, 'pending', project);

  await expect(phone ? stopPill(page) : pill(page)).toBeEnabled({
    timeout: 10_000,
  });
  await shot(page, 'flipped', project);
});

test('resume recording: a resume whose recorder never starts goes back to stopped and says so', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page, 'recordingResume=late-fail');
  await requestResume(page, phone);
  await confirmResume(page);
  await expect(phone ? stopPill(page) : pill(page)).toBeEnabled({
    timeout: 10_000,
  });

  // The server answered, then its recorder would not start.
  await expect(
    page.getByText('The recording couldn’t be resumed. Try again.')
  ).toBeVisible({ timeout: 10_000 });
  await expect(pill(page)).toHaveText('Recording stopped');
  await expect(phone ? resumePill(page) : pill(page)).toBeEnabled();
  await shot(page, 'late-fail', project);
});

test('resume recording: other participants get the Recording pill back when it resumes, and no resume', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  await open(page, 'recording=participant&stopped=true');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  // Joined while stopped: the pill says so, and offers nothing to resume.
  await expect(pill(page)).toHaveText('Recording stopped');
  await expect(pill(page)).toHaveRole('status');
  await expect(resumePill(page)).toHaveCount(0);

  // The owner resumes it elsewhere, without asking consent.
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: false })
    )
  );

  await expect(pill(page)).toHaveText('Recording resumed');
  await expect(pill(page)).toHaveRole('status');
  await expect(page.getByRole('dialog', NOTICE)).toHaveCount(0);
  await shot(page, 'participant-pill', project);
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording asks a participant who never agreed again, before anything is published', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  // Joined while stopped, so nobody asked; they turn their microphone on.
  await open(page, 'recording=participant&stopped=true&consent=ask');
  // The call bar's microphone; a modal notice hides it from the tree.
  const microphone = page
    .getByRole('group', { name: 'Microphone', includeHidden: true })
    .first();
  const micButton = (name: string) =>
    microphone.getByRole('button', { name, exact: true, includeHidden: true });
  await expect(micButton('Unmute microphone')).toBeAttached({
    timeout: 30_000,
  });
  await micButton('Unmute microphone').click();
  await expect(micButton('Mute microphone')).toBeAttached();

  // The owner, who asks consent, resumes it elsewhere.
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: true })
    )
  );

  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();
  // The same Join or Disconnect choice as on joining.
  await expect(notice.getByRole('button')).toHaveText(['Disconnect', 'Join']);
  // Their microphone went off before the recorder could hear it.
  await expect(micButton('Unmute microphone')).toBeAttached();
  await expect(micButton('Mute microphone')).toHaveCount(0);
  await shot(page, 'consent-again', project);

  // Joining turns back on what they had on.
  await notice.getByRole('button', { name: 'Join' }).click();
  await expect(notice).toBeHidden();
  await expect(micButton('Mute microphone')).toBeAttached();
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording does not ask a participant who agreed earlier', async ({
  page,
}) => {
  await open(page, 'recording=participant&consent=ask');
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible({ timeout: 30_000 });
  await notice.getByRole('button', { name: 'Join' }).click();
  await expect(notice).toBeHidden();
  const mute = page.getByRole('button', {
    name: 'Mute microphone',
    exact: true,
  });
  await expect(mute.first()).toBeAttached();

  await page.evaluate(() =>
    window.dispatchEvent(new Event('fixture-recording-stopped'))
  );
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: true })
    )
  );

  await expect(pill(page)).toHaveText('Recording resumed');
  await expect(notice).toHaveCount(0);
  await expect(mute.first()).toBeAttached();
});

/** The pill's (the phone's chip's) box, frame and dot, as drawn, with the pointer away from it. */
async function chip(page: Page) {
  await page.mouse.move(600, 500);
  await page.waitForTimeout(300);
  return pill(page).evaluate((element) => {
    const box = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    const dot = element.querySelector('[data-call-recording-dot]');
    if (!dot) throw new Error('the chip has no dot');
    const dotBox = dot.getBoundingClientRect();
    return {
      x: box.x,
      y: box.y,
      width: box.width,
      height: box.height,
      frame: {
        padding: style.padding,
        border: style.border,
        radius: style.borderRadius,
        background: style.backgroundColor,
        boxShadow: style.boxShadow,
        outline: style.outlineStyle,
        font: style.font,
        opacity: style.opacity,
      },
      dot: {
        x: dotBox.x - box.x,
        y: dotBox.y - box.y,
        width: dotBox.width,
        height: dotBox.height,
      },
      dotColor: getComputedStyle(dot).backgroundColor,
    };
  });
}

/**
 * Where the pill sits. The desktop bar is centered, so its pill's x follows
 * the width of what it says; only the phone's chip keeps its x.
 */
function place(box: { x: number; y: number; height: number }, phone: boolean) {
  return phone
    ? { x: box.x, y: box.y, height: box.height }
    : { y: box.y, height: box.height };
}

/** Whether the chip is what a pointer reaches across its face: nothing covers it. */
async function chipOnTop(page: Page) {
  // A closing confirm sheet still covers the page while it slides away.
  await expect(page.getByRole('dialog')).toHaveCount(0);
  return pill(page).evaluate((element) => {
    const box = element.getBoundingClientRect();
    return [
      [0.5, 0.5],
      [0.1, 0.5],
      [0.9, 0.5],
      [0.5, 0.15],
      [0.5, 0.85],
    ]
      .map(([fx, fy]) => {
        const hit = document.elementFromPoint(
          box.x + box.width * fx,
          box.y + box.height * fy
        );
        return hit && element.contains(hit) ? 'chip' : (hit?.outerHTML ?? '');
      })
      .filter((hit) => hit !== 'chip');
  });
}

for (const role of ['owner', 'participant'] as const) {
  test(`recording pill: the ${role}'s chip keeps its box and frame from Recording to Recording stopped, and stays`, async ({
    page,
  }, testInfo) => {
    const phone = testInfo.project.name === 'phone';
    await open(page, `recording=${role}`);
    await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
    const recording = await chip(page);

    if (role === 'owner') {
      await requestStop(page, phone);
      await page
        .getByRole('dialog')
        .getByRole('button', { name: 'Stop recording' })
        .click();
    } else {
      await page.evaluate(() =>
        window.dispatchEvent(new Event('fixture-recording-stopped'))
      );
    }
    await expect(pill(page)).toHaveText('Recording stopped');
    const stopped = await chip(page);

    // Same place, height and frame: only the text and the dot's color change.
    expect(place(stopped, phone)).toEqual(place(recording, phone));
    expect(stopped.frame).toEqual(recording.frame);
    expect(stopped.dot).toEqual(recording.dot);
    expect(stopped.dotColor).not.toEqual(recording.dotColor);

    // It stays while the recording is stopped.
    await page.waitForTimeout(5_000);
    await expect(pill(page)).toHaveText('Recording stopped');
    expect(await chip(page)).toEqual(stopped);
  });
}

for (const panel of [false, true]) {
  test(`recording pill: after a resume from the pill the chip is the one from before the stop, on top${panel ? ', with the discussion panel open' : ''}`, async ({
    page,
  }, testInfo) => {
    const phone = testInfo.project.name === 'phone';
    test.skip(phone && panel, 'The phone opens its discussion as a sheet.');
    await page.goto(
      `${PATH}?count=3&work=off&refresh=off&recording=owner${panel ? '&view=panel' : '&chat=off'}`
    );
    await page.locator('main').waitFor({ state: 'attached', timeout: 60_000 });
    await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
    const before = await chip(page);
    expect(await chipOnTop(page)).toEqual([]);

    await requestStop(page, phone);
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Stop recording' })
      .click();
    await expectResumeInPill(page, phone);
    expect(await chipOnTop(page)).toEqual([]);
    // Resumed from the pill, so the closing confirm hands focus back to it.
    await requestResume(page, phone);
    await confirmResume(page);

    await expect(pill(page)).toHaveText('Recording resumed');
    const resumed = await chip(page);
    expect(place(resumed, phone)).toEqual(place(before, phone));
    expect(resumed.frame).toEqual(before.frame);
    expect(await chipOnTop(page)).toEqual([]);
    await shot(
      page,
      `chip-resumed${panel ? '-panel' : ''}`,
      testInfo.project.name
    );

    await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
    expect(await chip(page)).toEqual(before);
    expect(await chipOnTop(page)).toEqual([]);
  });
}

test('recording pill: the owner’s chip keeps its box while its stop and resume wait for the server', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner&recordingLatency=2000');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });

  for (const [target, confirm] of [
    ['Recording stopped', 'Stop recording'],
    ['Recording resumed', 'Resume'],
  ] as const) {
    if (target === 'Recording stopped') await requestStop(page, phone);
    else await requestResume(page, phone);
    await page
      .getByRole('dialog')
      .getByRole('button', { name: confirm, exact: true })
      .click();
    await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
    await expect(pill(page)).toHaveText(target);
    const pending = await chip(page);
    await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
    if (target === 'Recording stopped')
      await shot(page, 'pending-stop', project);

    await expect(pill(page)).not.toHaveAttribute('aria-busy', 'true', {
      timeout: 10_000,
    });
    await expect(pill(page)).toHaveText(target);
    const settled = await chip(page);
    // The spinner takes the dot's place and size: nothing else moves.
    expect({
      x: pending.x,
      y: pending.y,
      width: pending.width,
      height: pending.height,
    }).toEqual({
      x: settled.x,
      y: settled.y,
      width: settled.width,
      height: settled.height,
    });
    expect(pending.frame).toEqual(settled.frame);
    expect(pending.dot).toEqual(settled.dot);
  }
});

for (const [width, height] of [
  [360, 780],
  [390, 844],
] as const) {
  test.describe(`${width} px wide`, () => {
    test.use({ viewport: { width, height } });

    test(`recording pill: the stopped chip covers no tile’s volume control on a ${width} px phone`, async ({
      page,
    }, testInfo) => {
      const project = testInfo.project.name;
      test.skip(project !== 'phone', 'Phone tiles always show their actions.');
      await openStoppedAsOwner(page);
      const volumes = page.locator(
        '[data-call-tile] button[aria-label="Volume"]'
      );
      await expect(volumes.first()).toBeVisible();
      // Two columns of tiles: the first's volume sits by the chip.
      expect(await volumes.count()).toBeGreaterThanOrEqual(2);

      const covered = await page.evaluate(() => {
        const chip = document
          .querySelector('[data-call-recording-indicator]')
          ?.getBoundingClientRect();
        if (!chip) throw new Error('no recording chip');
        const buttons = document.querySelectorAll(
          '[data-call-tile] button[aria-label="Volume"]'
        );
        return [...buttons].flatMap((button, index) => {
          const box = button.getBoundingClientRect();
          const overlaps =
            box.left < chip.right &&
            chip.left < box.right &&
            box.top < chip.bottom &&
            chip.top < box.bottom;
          const hit = document.elementFromPoint(
            box.x + box.width / 2,
            box.y + box.height / 2
          );
          const reached = !!hit && button.contains(hit);
          return overlaps || !reached
            ? [{ index, overlaps, hit: hit?.outerHTML.slice(0, 120) }]
            : [];
        });
      });
      expect(covered).toEqual([]);
      await shot(page, `chip-stopped-tiles-${width}`, project);
    });
  });
}

for (const theme of ['dark', 'light'] as const) {
  for (const role of ['owner', 'participant'] as const) {
    test(`recording pill: the ${role}'s chip has an opaque backing in ${theme} mode, so nothing behind it shows through`, async ({
      page,
    }, testInfo) => {
      test.skip(
        testInfo.project.name !== 'phone',
        'Desktop shows the recording in the control bar, over no tile.'
      );
      await page.goto(
        `${PATH}?count=3&chat=off&work=off&refresh=off&speaking=true&theme=${theme}&recording=${role}`
      );
      await page
        .locator('main')
        .waitFor({ state: 'attached', timeout: 60_000 });
      await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });

      const backing = await pill(page).evaluate((element) => {
        const backing = element.closest('[data-call-recording-backing]');
        if (!backing) throw new Error('the chip has no backing');
        // The color as painted: its alpha whatever color space it is in.
        const canvas = document.createElement('canvas');
        canvas.width = 1;
        canvas.height = 1;
        const context = canvas.getContext('2d');
        if (!context) throw new Error('no canvas');
        context.fillStyle = getComputedStyle(backing).backgroundColor;
        context.fillRect(0, 0, 1, 1);
        const box = element.getBoundingClientRect();
        const backingBox = backing.getBoundingClientRect();
        return {
          alpha: context.getImageData(0, 0, 1, 1).data[3],
          covers:
            backingBox.left <= box.left &&
            backingBox.top <= box.top &&
            backingBox.right >= box.right &&
            backingBox.bottom >= box.bottom,
          sameBox:
            Math.abs(backingBox.width - box.width) < 0.5 &&
            Math.abs(backingBox.height - box.height) < 0.5,
          radius:
            getComputedStyle(backing).borderRadius ===
            getComputedStyle(element).borderRadius,
        };
      });
      expect(backing).toEqual({
        alpha: 255,
        covers: true,
        sameBox: true,
        radius: true,
      });
      await shot(page, `chip-backing-${role}-${theme}`, testInfo.project.name);
    });
  }
}
