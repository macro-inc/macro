import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/agent-screen/browser-test/viewer.html';
const dmHeader = '/src/features/agent-screen/browser-test/dm-header.html';
// Set to keep a PNG of each state for review.
const shots = process.env.AGENT_SCREEN_SHOTS_DIR;

async function open(page: Page, query: string) {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(`${fixture}?${query}`, { waitUntil: 'networkidle' });
  return errors;
}

/**
 * WCAG contrast of an element's text against the first opaque background
 * behind it, colours resolved by painting them (any CSS colour syntax).
 */
function textContrast(element: Element): number {
  const rgb = (css: string) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('no 2d context');
    context.fillStyle = '#fff';
    context.fillRect(0, 0, 1, 1);
    context.fillStyle = css;
    context.fillRect(0, 0, 1, 1);
    return [...context.getImageData(0, 0, 1, 1).data.slice(0, 3)];
  };
  const luminance = ([r, g, b]: number[]) => {
    const linear = (value: number) => {
      const v = value / 255;
      return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    };
    return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  };
  let behind: Element | null = element;
  let background = 'rgb(255, 255, 255)';
  while (behind) {
    const color = getComputedStyle(behind).backgroundColor;
    if (color && color !== 'transparent' && !/rgba\(.*, 0\)$/.test(color)) {
      background = color;
      break;
    }
    behind = behind.parentElement;
  }
  const [lighter, darker] = [
    luminance(rgb(getComputedStyle(element).color)),
    luminance(rgb(background)),
  ].sort((a, b) => b - a);
  return (lighter + 0.05) / (darker + 0.05);
}

async function shot(page: Page, name: string) {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
}

for (const theme of ['light', 'dark'] as const) {
  test.describe(`desktop split, ${theme}`, () => {
    test.use({
      viewport: { width: 640, height: 680 },
      contextOptions: { reducedMotion: 'reduce' },
    });

    test('driving: the pill is one line inside the picture and the frame goes all round it', async ({
      page,
    }) => {
      const errors = await open(page, `state=drive&width=600&theme=${theme}`);
      const pill = page.locator('[data-screen-driving-pill]');
      await expect(pill).toBeVisible();
      // The agent keeps running; only its use of the computer waits.
      await expect(pill).toContainText(
        'You’re driving · Eve waits to use the computer'
      );
      await expect(pill).toContainText('Hold Esc to hand back');
      // Amber text that reads: at least 4.5:1 on its background.
      expect(await pill.evaluate(textContrast)).toBeGreaterThanOrEqual(4.5);
      await expect(page.getByRole('status')).toHaveText('You’re driving');

      const box = (await pill.boundingBox())!;
      expect(box.height).toBeLessThan(30);
      const stage = (await page
        .getByRole('img', { name: 'Eve’s desktop' })
        .boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(stage.x);
      expect(box.x + box.width).toBeLessThanOrEqual(stage.x + stage.width);

      // The driving frame is drawn over the picture, on its own box.
      const edge = page.locator('[data-screen-picture-edge="driven"]');
      await expect(edge).toHaveCSS('outline-style', 'solid');
      const frame = (await edge.boundingBox())!;
      expect(frame.width).toBeGreaterThan(500);
      expect(frame.height / frame.width).toBeCloseTo(800 / 1280, 1);
      await shot(page, `desktop-600-drive-${theme}`);
      expect(errors).toEqual([]);
    });

    test('Hand back confirms by keyboard without a note', async ({ page }) => {
      await open(page, `state=drive&theme=${theme}`);
      const handBack = page.getByRole('button', { name: 'Hand back' });
      await handBack.press('Enter');
      const confirmation = page.getByRole('dialog');
      await expect(
        confirmation.getByRole('heading', { name: 'Hand back to Eve' })
      ).toBeVisible();
      await expect(confirmation.getByRole('textbox')).toHaveCount(0);
      const cancel = confirmation.getByRole('button', { name: 'Cancel' });
      await expect(cancel).toBeFocused();
      await shot(page, `desktop-hand-back-${theme}`);

      await page.keyboard.press('Escape');
      await expect(confirmation).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('You’re driving');

      await handBack.press('Enter');
      await cancel.click();
      await expect(confirmation).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('You’re driving');

      await handBack.press('Enter');
      await confirmation
        .getByRole('button', { name: 'Hand back' })
        .press('Enter');
      await expect(confirmation).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('Live');
    });

    test('driving: Ctrl+C copies out of the computer onto this one', async ({
      page,
      context,
    }) => {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      for (const secret of [false, true]) {
        await open(
          page,
          `state=drive&theme=${theme}${secret ? '&secret' : ''}`
        );
        await page.evaluate(() => navigator.clipboard.writeText('before'));
        const keyboard = page.getByRole('textbox', {
          name: 'Keyboard for Eve’s desktop',
        });
        await keyboard.focus();
        await page.keyboard.press('Control+c');
        // The stand-in guest answers in 150 ms; the copy waits up to 2 s.
        await expect
          .poll(() => page.evaluate(() => navigator.clipboard.readText()), {
            timeout: 3000,
          })
          .toBe(secret ? 'before' : 'Invoice #2041');
        if (secret) {
          await page.waitForTimeout(2200);
          expect(
            await page.evaluate(() => navigator.clipboard.readText())
          ).toBe('before');
        }
      }
    });

    test('driving in a narrow split keeps the pill on one line', async ({
      page,
    }) => {
      await open(page, `state=drive&width=380&theme=${theme}`);
      const pill = page.locator('[data-screen-driving-pill]');
      await expect(pill).toContainText('Hold Esc');
      expect((await pill.boundingBox())!.height).toBeLessThan(30);
      await shot(page, `desktop-380-drive-${theme}`);
    });

    test('watching: the picture shows its edge, Stop watching is neutral', async ({
      page,
    }) => {
      await open(page, `state=watch&width=600&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Live');
      await expect(page.locator('[data-screen-picture-edge=""]')).toBeVisible();
      await expect(page.locator('[data-screen-driving-pill]')).toHaveCount(0);
      const stop = page.getByRole('button', { name: 'Stop watching' });
      await expect(stop).toBeVisible();
      await expect(stop).not.toHaveClass(/danger/);
      await shot(page, `desktop-600-watch-${theme}`);
    });

    test('watching: a click on the picture asks before taking control, Esc keeps watching', async ({
      page,
    }) => {
      const errors = await open(page, `state=watch&width=600&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Live');
      const picture = page.getByRole('img', { name: 'Eve’s desktop' });
      await picture.click({ position: { x: 120, y: 120 } });
      const prompt = page.getByRole('dialog', { name: 'Take control?' });
      await expect(prompt).toBeVisible();
      await expect(prompt).toContainText(
        'This stops Eve from using the computer.'
      );
      const takeControl = prompt.getByRole('button', { name: 'Take control' });
      await expect(takeControl).toBeFocused();
      // Inside the picture, not under the controls.
      const box = (await prompt.boundingBox())!;
      const stage = (await picture.boundingBox())!;
      expect(box.y).toBeGreaterThanOrEqual(stage.y);
      expect(box.y + box.height).toBeLessThanOrEqual(stage.y + stage.height);
      await shot(page, `desktop-600-take-control-prompt-${theme}`);

      await page.keyboard.press('Escape');
      await expect(prompt).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('Live');

      // Typing at the picture asks too.
      await page
        .getByRole('textbox', { name: 'Keyboard for Eve’s desktop' })
        .focus();
      await page.keyboard.press('h');
      await expect(prompt).toBeVisible();
      await takeControl.press('Enter');
      await expect(prompt).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('You’re driving');
      await expect(
        page.getByRole('textbox', { name: 'Keyboard for Eve’s desktop' })
      ).toBeFocused();
      await shot(page, `desktop-600-take-control-after-${theme}`);
      expect(errors).toEqual([]);
    });

    test('someone else driving: a click on the picture asks nothing', async ({
      page,
    }) => {
      await open(page, `state=other&width=600&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Sam is driving');
      await page
        .getByRole('img', { name: 'Eve’s desktop' })
        .click({ position: { x: 120, y: 120 } });
      await page.waitForTimeout(400);
      await expect(page.getByRole('dialog')).toHaveCount(0);
    });

    test('someone else driving: the pill says only what the agent does', async ({
      page,
    }) => {
      await open(page, `state=other&width=600&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Sam is driving');
      const pill = page.locator('[data-screen-driving-pill]');
      await expect(pill).toHaveText('Eve isn’t paused and keeps working');
      await shot(page, `desktop-600-other-${theme}`);
    });

    test('the real DM top bar: the Offline chip, then the action labels, yield before the agent avatar and name', async ({
      page,
    }) => {
      // It loads the header at up to 16 widths.
      test.setTimeout(240_000);
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(error.message));
      // The stubs answer the header's own data; nothing reaches a backend.
      await page.route('**/__macro_dev/**', (route) => route.abort());
      const chip = page.locator('[data-agent-dm-chip="offline"]');
      const title = page.getByText('Eve', { exact: true });
      const truncated = () =>
        title.evaluate((span) => span.scrollWidth > span.clientWidth);

      // Room for both: the chip keeps its label.
      await page.goto(`${dmHeader}?width=600&theme=${theme}`, {
        waitUntil: 'networkidle',
      });
      await expect(chip).toHaveText('Offline');
      await expect(chip).not.toHaveAttribute('data-compact');
      await expect(page.getByRole('button', { name: 'Screen' })).toBeVisible();
      expect(await truncated()).toBe(false);
      await shot(page, `dm-header-600-${theme}`);

      // Narrowing the pane: the chip drops to its dot first, then the
      // actions lose their labels, and the agent's avatar and name stay
      // whole throughout. The widths where each step happens depend on the
      // header's other contents and the font, so scan for them.
      type Step = {
        width: number;
        compact: boolean;
        labelsHidden: boolean;
        nameCut: boolean;
      };
      const steps: Step[] = [];
      for (let width = 600; width >= 300; width -= 20) {
        await page.goto(`${dmHeader}?width=${width}&theme=${theme}`, {
          waitUntil: 'networkidle',
        });
        await expect(chip).toBeVisible();
        await page.evaluate(() => document.fonts.ready);
        const nameCut = await title.evaluate((span) => {
          if (span.scrollWidth > span.clientWidth) return true;
          const avatar = span.previousElementSibling;
          const sensor = span.closest('.overflow-hidden');
          if (!avatar || !sensor) return true;
          const inner = avatar.getBoundingClientRect();
          const outer = sensor.getBoundingClientRect();
          return inner.left < outer.left || inner.right > outer.right;
        });
        steps.push({
          width,
          compact: (await chip.getAttribute('data-compact')) !== null,
          labelsHidden: await page
            .locator('[data-header-action-label]')
            .first()
            .isHidden(),
          nameCut,
        });
        if (steps.at(-1)?.labelsHidden) break;
      }
      const compactAt = steps.find((step) => step.compact);
      const labelsHiddenAt = steps.find((step) => step.labelsHidden);
      expect(compactAt, JSON.stringify(steps)).toBeDefined();
      expect(labelsHiddenAt, JSON.stringify(steps)).toBeDefined();
      // The chip yields first (at a wider pane), then the labels.
      expect(compactAt?.width).toBeGreaterThan(labelsHiddenAt?.width ?? 0);
      for (const step of steps) {
        if (step.width < (compactAt?.width ?? 0)) {
          expect(step.compact, JSON.stringify(step)).toBe(true);
        }
        expect(step.nameCut, JSON.stringify(step)).toBe(false);
      }
      await expect(chip).toHaveAttribute('title', 'Offline');
      await expect(page.getByRole('button', { name: 'Screen' })).toBeVisible();
      await shot(page, `dm-header-${labelsHiddenAt?.width}-${theme}`);
      expect(errors).toEqual([]);
    });
  });

  test.describe(`viewer states, ${theme}`, () => {
    test.use({
      viewport: { width: 1320, height: 1040 },
      contextOptions: { reducedMotion: 'reduce' },
    });

    test('popped out: its own heading, and the picture at 16:9 across a wide dialog', async ({
      page,
    }) => {
      const errors = await open(page, `view=popout&theme=${theme}`);
      // Named, as the touch drawer is, so a screen reader says whose screen.
      const dialog = page.getByRole('dialog', { name: 'Eve' });
      await expect(dialog.getByRole('status')).toHaveText('Live');
      await expect(dialog.getByText('Eve’s desktop')).toBeVisible();
      // No pop-out button inside a pop-out.
      await expect(dialog.getByRole('button', { name: 'Pop out' })).toHaveCount(
        0
      );
      const stage = (await dialog
        .getByRole('img', { name: 'Eve’s desktop' })
        .boundingBox())!;
      expect(stage.width).toBeGreaterThan(1000);
      expect(stage.width / stage.height).toBeCloseTo(16 / 9, 1);
      const box = (await dialog.boundingBox())!;
      expect(box.y + box.height).toBeLessThanOrEqual(1040);
      await shot(page, `popout-${theme}`);
      expect(errors).toEqual([]);
    });

    test('popped out while driving: the driving pill sits in the heading row, off the guest picture', async ({
      page,
    }) => {
      await open(page, `view=popout&state=drive&theme=${theme}`);
      const dialog = page.getByRole('dialog', { name: 'Eve' });
      const pill = dialog.locator('[data-screen-driving-pill]');
      await expect(pill).toContainText('Hold Esc to hand back');
      const stage = (await dialog
        .getByRole('img', { name: 'Eve’s desktop' })
        .boundingBox())!;
      const box = (await pill.boundingBox())!;
      expect(box.y + box.height).toBeLessThanOrEqual(stage.y);
      expect(box.height).toBeLessThan(30);
      await shot(page, `popout-drive-${theme}`);
    });

    test('reconnecting keeps the last picture under the overlay', async ({
      page,
    }) => {
      await open(page, `state=reconnect&width=800&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Reconnecting');
      await expect(page.getByText('Showing the last picture.')).toBeVisible();
      // The dropped connection's picture is still in the stage.
      const kept = page.locator('[data-screen-last-picture]');
      await expect(kept).toHaveCount(1);
      await expect(kept.getByText('Inbox', { exact: true })).toBeAttached();
      expect((await kept.boundingBox())!.width).toBeGreaterThan(300);
      await shot(page, `reconnect-${theme}`);
    });

    test('too many screens: its own end with Try again, no last picture, no Take over', async ({
      page,
    }) => {
      await open(page, `state=toomany&width=800&theme=${theme}`);
      await expect(
        page.getByText('Too many screens are open for this computer')
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'Try again' })
      ).toBeVisible();
      await expect(page.getByText('Showing the last picture')).toHaveCount(0);
      await expect(page.getByText('Reconnecting')).toHaveCount(0);
      await expect(page.getByRole('button', { name: /Take over/ })).toHaveCount(
        0
      );
      await shot(page, `toomany-${theme}`);
    });

    test('asleep and turning on: no Take over; turning on says so through the boot, then live', async ({
      page,
    }) => {
      await open(page, `state=asleep&width=800&theme=${theme}`);
      await expect(page.getByText('Eve’s computer is asleep')).toBeVisible();
      await expect(page.getByRole('button', { name: /Take over/ })).toHaveCount(
        0
      );
      await shot(page, `asleep-${theme}`);

      await page.getByRole('button', { name: 'Turn on' }).click();
      await expect(page.getByText('Turning Eve’s computer on…')).toBeVisible();
      // The header chip names the same state.
      await expect(page.getByRole('status')).toHaveText('Turning on');
      await expect(page.getByRole('button', { name: /Take over/ })).toHaveCount(
        0
      );
      await shot(page, `turning-on-${theme}`);
      // The boot's unreachable screen is not a reconnect error.
      for (let check = 0; check < 8; check++) {
        await expect(page.getByText('Reconnecting')).toHaveCount(0);
        await expect(page.getByText(/Couldn’t reach/)).toHaveCount(0);
        if ((await page.getByRole('status').textContent()) === 'Live') break;
        await page.waitForTimeout(500);
      }
      await expect(page.getByRole('status')).toHaveText('Live');
    });

    test('after Stop watching only View screen again is offered', async ({
      page,
    }) => {
      await open(page, `state=stopped&width=800&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Live');
      await page.getByRole('button', { name: 'Stop watching' }).click();
      await expect(page.getByText('You stopped watching')).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'View screen again' })
      ).toBeVisible();
      await expect(page.getByRole('button', { name: /Take over/ })).toHaveCount(
        0
      );
      await shot(page, `stopped-${theme}`);
    });
  });

  test.describe(`phone, ${theme}`, () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
      contextOptions: { reducedMotion: 'reduce' },
    });

    test('Hand back confirms by touch without a note', async ({ page }) => {
      await open(page, `view=phone&state=drive&theme=${theme}`);
      const handBack = page.getByRole('button', { name: 'Hand back' });
      await handBack.tap();
      const confirmation = page.getByRole('dialog');
      await expect(
        confirmation.getByRole('heading', { name: 'Hand back to Eve' })
      ).toBeVisible();
      await expect(confirmation.getByRole('textbox')).toHaveCount(0);
      await expect(confirmation).toBeFocused();
      await shot(page, `phone-hand-back-${theme}`);

      await confirmation.getByRole('button', { name: 'Cancel' }).tap();
      await expect(confirmation).not.toBeVisible();
      await expect(handBack).toBeFocused();
      await expect(page.getByRole('status')).toHaveText('You’re driving');

      await handBack.tap();
      await confirmation.getByRole('button', { name: 'Hand back' }).tap();
      await expect(confirmation).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('Live');
    });

    test('watching: a tap on the picture asks before taking control; a double tap only zooms', async ({
      page,
    }) => {
      const errors = await open(page, `view=phone&state=watch&theme=${theme}`);
      await expect(page.getByRole('status')).toHaveText('Live');
      const picture = page.getByRole('img', { name: 'Eve’s desktop' });
      const box = (await picture.boundingBox())!;
      const at = { x: box.x + box.width / 2, y: box.y + box.height / 3 };

      // A double tap zooms and asks nothing.
      await page.touchscreen.tap(at.x, at.y);
      await page.touchscreen.tap(at.x, at.y);
      await page.waitForTimeout(500);
      const prompt = page.getByRole('dialog', { name: 'Take control?' });
      await expect(prompt).toHaveCount(0);
      await page.touchscreen.tap(at.x, at.y);
      await page.touchscreen.tap(at.x, at.y);
      await page.waitForTimeout(500);

      await page.touchscreen.tap(at.x, at.y);
      await expect(prompt).toBeVisible();
      await expect(prompt).toContainText(
        'This stops Eve from using the computer.'
      );
      await shot(page, `phone-take-control-prompt-${theme}`);

      await prompt.getByRole('button', { name: 'Cancel' }).tap();
      await expect(prompt).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('Live');

      await page.touchscreen.tap(at.x, at.y);
      await prompt.getByRole('button', { name: 'Take control' }).tap();
      await expect(prompt).not.toBeVisible();
      await expect(page.getByRole('status')).toHaveText('You’re driving');
      await shot(page, `phone-take-control-after-${theme}`);
      expect(errors).toEqual([]);
    });

    for (const state of ['watch', 'drive'] as const) {
      test(`${state}: full screen, no repeated title, the picture fills the view`, async ({
        page,
      }) => {
        const errors = await open(
          page,
          `view=phone&state=${state}&theme=${theme}`
        );
        expect(await page.evaluate(() => innerWidth)).toBe(390);
        await expect(page.getByRole('status')).toHaveText(
          state === 'drive' ? 'You’re driving' : 'Live'
        );
        // The dock and New stand down while the screen shows.
        await expect(page.getByTestId('dock')).toHaveCount(0);
        await expect(page.getByTestId('new-button')).toHaveCount(0);
        await expect(
          page.getByText('Eve’s desktop', { exact: true })
        ).toHaveCount(1);
        const stage = (await page
          .getByRole('img', { name: 'Eve’s desktop' })
          .boundingBox())!;
        expect(stage.height).toBeGreaterThan(400);
        if (state === 'drive') {
          // The phone's line is short: the agent's wait goes without saying.
          const strip = page.locator('span.truncate', {
            hasText: 'You’re driving',
          });
          await expect(strip).toBeVisible();
          expect(await strip.evaluate(textContrast)).toBeGreaterThanOrEqual(
            4.5
          );
        }
        await shot(page, `phone-${state}-${theme}`);
        expect(errors).toEqual([]);
      });
    }
  });
}

test.describe('the agent status line', () => {
  test.use({ contextOptions: { reducedMotion: 'reduce' } });

  for (const theme of ['light', 'dark'] as const) {
    test(`desktop split: one muted line at the foot of the picture while the agent works, ${theme}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 640, height: 680 });
      const errors = await open(
        page,
        `state=watch&activity=working&width=600&theme=${theme}`
      );
      const line = page.locator('[data-screen-activity="working"]');
      await expect(line).toHaveText('Solving the CAPTCHA on the sign-in page…');
      // Inside the picture, along its bottom edge, on one line.
      const stage = (await page
        .getByRole('img', { name: 'Eve’s desktop' })
        .boundingBox())!;
      const box = (await line.boundingBox())!;
      expect(box.y + box.height).toBeLessThanOrEqual(stage.y + stage.height);
      expect(box.y).toBeGreaterThan(stage.y + stage.height - 48);
      expect(box.height).toBeLessThan(30);
      expect(await line.evaluate(textContrast)).toBeGreaterThanOrEqual(4.5);
      await shot(page, `status-desktop-working-${theme}`);
      expect(errors).toEqual([]);
    });
  }

  test('desktop split: idle reads as a still, plain line', async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 680 });
    await open(page, 'state=watch&activity=idle&width=600');
    const line = page.locator('[data-screen-activity="idle"]');
    await expect(line).toHaveText('Next: Weekly report, Monday 9:00');
    await expect(line.locator('.animate-pulse')).toHaveCount(0);
    await shot(page, 'status-desktop-idle-light');
  });

  test('desktop split: a long line is cut with an ellipsis, not wrapped', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 440, height: 680 });
    await open(page, 'state=watch&activity=long&width=400');
    const text = page.locator('[data-screen-activity="working"] .truncate');
    await expect(text).toBeVisible();
    expect(
      await text.evaluate((span) => span.scrollWidth > span.clientWidth)
    ).toBe(true);
    expect((await text.boundingBox())!.height).toBeLessThan(24);
    await shot(page, 'status-desktop-long-light');
  });

  test('while someone drives the driving pill speaks, not the status line', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 640, height: 680 });
    await open(page, 'state=other&activity=working&width=600');
    await expect(page.locator('[data-screen-driving-pill]')).toBeVisible();
    await expect(page.locator('[data-screen-activity]')).toHaveCount(0);
  });

  test('listening: a badge over the picture, also while someone drives', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 640, height: 680 });
    await open(page, 'state=watch&activity=listening&width=600');
    const badge = page.locator('[data-agent-listening]');
    await expect(badge).toHaveText('Listening');
    const stage = (await page
      .getByRole('img', { name: 'Eve’s desktop' })
      .boundingBox())!;
    const box = (await badge.boundingBox())!;
    expect(box.y).toBeLessThan(stage.y + 48);
    expect(box.x).toBeLessThan(stage.x + 48);
    await shot(page, 'status-desktop-listening-light');

    await open(page, 'state=other&activity=listening&width=600');
    await expect(page.locator('[data-agent-listening]')).toBeVisible();
  });

  test('no line before the agent has said anything', async ({ page }) => {
    await page.setViewportSize({ width: 640, height: 680 });
    await open(page, 'state=watch&width=600');
    await expect(page.getByRole('status')).toHaveText('Live');
    await expect(page.locator('[data-screen-activity]')).toHaveCount(0);
  });

  test('popped out: the line sits at the foot of the wide picture', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1320, height: 1040 });
    await open(page, 'view=popout&activity=working');
    const dialog = page.getByRole('dialog', { name: 'Eve' });
    await expect(dialog.locator('[data-screen-activity="working"]')).toHaveText(
      'Solving the CAPTCHA on the sign-in page…'
    );
    await shot(page, 'status-popout-light');
  });

  test.describe('phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    test('the bottom panel line says what the agent does, then who drives once someone does', async ({
      page,
    }) => {
      await open(page, 'view=phone&state=watch&activity=working');
      const line = page.locator('[data-screen-activity="working"]');
      await expect(line).toHaveText('Solving the CAPTCHA on the sign-in page…');
      // In the panel under the picture, not over it.
      const stage = (await page
        .getByRole('img', { name: 'Eve’s desktop' })
        .boundingBox())!;
      expect((await line.boundingBox())!.y).toBeGreaterThanOrEqual(
        stage.y + stage.height
      );
      await shot(page, 'status-phone-working-light');

      await open(page, 'view=phone&state=other&activity=working');
      await expect(
        page.getByText('Eve isn’t paused and keeps working')
      ).toBeVisible();
      await expect(page.locator('[data-screen-activity]')).toHaveCount(0);
    });
  });

  test('the real DM top bar: the running agent’s line after the tabs, cut as it narrows', async ({
    page,
  }) => {
    test.setTimeout(240_000);
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.route('**/__macro_dev/**', (route) => route.abort());
    const chip = page.locator('[data-agent-dm-chip="activity"]');
    const tabs = page.getByLabel('Channel sections').first();
    const panelToggle = page.getByRole('button', {
      name: /teammate details/,
    });
    const call = page.getByRole('button', { name: 'Call' });

    await page.goto(`${dmHeader}?agent=working&teammate&width=1100`, {
      waitUntil: 'networkidle',
    });
    await expect(chip).toHaveText('Solving the CAPTCHA on the sign-in page…');
    await expect(chip).toHaveAttribute('data-activity-kind', 'working');
    await expect(chip).not.toHaveAttribute('data-compact');
    await expect(chip).toHaveAttribute(
      'title',
      'Solving the CAPTCHA on the sign-in page…'
    );
    // Left, right after the tabs, before every action.
    const chipBox = (await chip.boundingBox())!;
    const tabsBox = (await tabs.boundingBox())!;
    expect(chipBox.x).toBeGreaterThanOrEqual(tabsBox.x + tabsBox.width);
    expect(chipBox.x - (tabsBox.x + tabsBox.width)).toBeLessThan(24);
    // The side panel's own button, right of Call, not in its group.
    await expect(panelToggle).toBeVisible();
    if (await call.isVisible()) {
      const callBox = (await call.boundingBox())!;
      const toggleBox = (await panelToggle.boundingBox())!;
      expect(toggleBox.x).toBeGreaterThan(callBox.x + callBox.width);
    }
    // Framed on its own, not inside Call's group.
    if (await call.isVisible()) {
      expect(
        await page.evaluate(
          ([toggle, callButton]) =>
            (toggle as Element | null)?.closest('[role="group"]') !==
            (callButton as Element | null)?.closest('[role="group"]'),
          [await panelToggle.elementHandle(), await call.elementHandle()]
        )
      ).toBe(true);
    }
    await shot(page, 'status-dm-header-wide-light');

    // A long line gives up width with an ellipsis as the header narrows;
    // the agent's name stays whole.
    let cutAt: number | undefined;
    for (let width = 900; width >= 440 && cutAt === undefined; width -= 40) {
      await page.goto(`${dmHeader}?agent=long&teammate&width=${width}`, {
        waitUntil: 'networkidle',
      });
      await expect(chip).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const cut = await chip
        .locator('.truncate')
        .evaluate((span) => span.scrollWidth > span.clientWidth);
      if (cut) cutAt = width;
    }
    expect(cutAt).toBeDefined();
    await expect(chip).toHaveAttribute(
      'title',
      'Comparing the quarterly vendor invoices against the purchase orders'
    );
    const title = page.getByText('Eve', { exact: true });
    await expect(title).toBeVisible();
    expect(
      await title.evaluate((span) => span.scrollWidth > span.clientWidth)
    ).toBe(false);
    await shot(page, 'status-dm-header-cut-light');

    await page.goto(`${dmHeader}?agent=working&teammate&width=420`, {
      waitUntil: 'networkidle',
    });
    await expect(title).toBeVisible();
    await shot(page, 'status-dm-header-narrow-light');

    await page.goto(`${dmHeader}?agent=idle&teammate&width=1100&theme=dark`, {
      waitUntil: 'networkidle',
    });
    await expect(chip).toHaveText('Next: Weekly report, Monday 9:00');
    await expect(chip).toHaveAttribute('data-activity-kind', 'idle');
    await shot(page, 'status-dm-header-idle-dark');
    expect(errors).toEqual([]);
  });

  test.describe('DM top bar on a phone', () => {
    test.use({
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
    });

    test('the line reads under the agent’s name, cut to one line', async ({
      page,
    }) => {
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(error.message));
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto(`${dmHeader}?agent=long&teammate&width=374`, {
        waitUntil: 'networkidle',
      });
      // The side panel's own island, right of Call.
      const panelToggle = page.getByRole('button', {
        name: /teammate details/,
      });
      await expect(panelToggle).toBeVisible();
      const call = page.getByRole('button', { name: 'Call' });
      if (await call.isVisible()) {
        const callBox = (await call.boundingBox())!;
        const toggleBox = (await panelToggle.boundingBox())!;
        expect(toggleBox.x).toBeGreaterThan(callBox.x + callBox.width);
      }
      const line = page.locator('[data-agent-dm-activity="working"]');
      await expect(line).toHaveText(
        'Comparing the quarterly vendor invoices against the purchase orders'
      );
      const title = page.getByText('Eve', { exact: true });
      await expect(title).toBeVisible();
      // Under the name, on one cut line, inside the pane.
      const lineBox = (await line.boundingBox())!;
      const titleBox = (await title.boundingBox())!;
      expect(lineBox.y).toBeGreaterThanOrEqual(
        titleBox.y + titleBox.height - 2
      );
      expect(lineBox.height).toBeLessThan(20);
      const text = line.locator('.truncate');
      expect(
        await text.evaluate((span) => span.scrollWidth > span.clientWidth)
      ).toBe(true);
      expect(await line.evaluate(textContrast)).toBeGreaterThanOrEqual(4.5);
      await shot(page, 'status-dm-header-phone-light');

      // Not running: no line; the composer banner says why.
      await page.goto(`${dmHeader}?agent=offline&width=374`, {
        waitUntil: 'networkidle',
      });
      await expect(title).toBeVisible();
      await expect(page.locator('[data-agent-dm-activity]')).toHaveCount(0);
      expect(errors).toEqual([]);
    });
  });
});

test('a canceled handshake and a decoded frame produce one summary each in the same journey', async ({
  page,
}) => {
  const attempts: URL[] = [];
  const summaries: Record<string, string | number>[] = [];

  await page.route('**/screen-attempt-otlp', async (route) => {
    const body: {
      resourceSpans: {
        scopeSpans: {
          spans: {
            name: string;
            attributes: {
              key: string;
              value: { stringValue?: string; intValue?: string };
            }[];
          }[];
        }[];
      }[];
    } = route.request().postDataJSON();

    for (const { scopeSpans } of body.resourceSpans) {
      for (const { spans } of scopeSpans) {
        for (const span of spans) {
          if (span.name !== 'computer.screen.connect') continue;
          summaries.push(
            Object.fromEntries(
              span.attributes.map(({ key, value }) => [
                key,
                value.stringValue ?? Number(value.intValue),
              ])
            )
          );
        }
      }
    }
    await route.fulfill({ json: {} });
  });

  await page.routeWebSocket('**/screen-attempt-fixture?*', (socket) => {
    attempts.push(new URL(socket.url()));
    // Let the first attempt reach the WebSocket, then wait for the retry.
    if (attempts.length === 1) return;

    socket.send(Buffer.from('RFB 003.008\n'));
    let step = 0;
    let requestedFrame = false;
    socket.onMessage((message) => {
      if (typeof message === 'string') return;
      step += 1;
      if (step === 1) socket.send(Buffer.from([1, 1]));
      if (step === 2) socket.send(Buffer.alloc(4));
      if (step === 3) {
        // ServerInit for a 1x1 desktop, 32bpp true color.
        socket.send(
          Buffer.from([
            0, 1, 0, 1, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0,
            0, 0, 0, 0,
          ])
        );
      }
      if (message[0] === 3 && !requestedFrame) {
        requestedFrame = true;
        socket.send(Buffer.alloc(4)); // Empty update before any pixels.
      } else if (message[0] === 3) {
        // One FramebufferUpdate containing a single raw rectangle.
        socket.send(
          Buffer.from([
            0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 255, 0,
          ])
        );
      }
    });
  });

  const errors = await open(page, 'state=telemetry');
  expect(errors).toEqual([]);
  await expect.poll(() => attempts.length).toBe(1);
  await page.getByRole('button', { name: 'Restart fixture' }).click();

  await expect.poll(() => summaries.length).toBe(2);
  const journey = attempts[0].searchParams.get('journey');
  expect(journey).toBeTruthy();
  expect(
    attempts.map((attempt) => attempt.searchParams.get('journey'))
  ).toEqual([journey, journey]);
  expect(
    attempts.map((attempt) => attempt.searchParams.get('attempt'))
  ).toEqual(['1', '2']);
  expect(summaries).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        'screen.journey.id': journey,
        'screen.attempt': 0,
        'screen.connect_generation': 1,
        'screen.terminal_stage': 'socket_upgrade',
        'screen.close_reason': 'canceled',
      }),
      expect.objectContaining({
        'screen.journey.id': journey,
        'screen.attempt': 0,
        'screen.connect_generation': 2,
        'screen.terminal_stage': 'first_frame',
        'screen.close_reason': 'ready',
      }),
    ])
  );
  const completed = summaries.find(
    (summary) => summary['screen.connect_generation'] === 2
  );
  expect(completed?.['screen.bytes_received']).toBeGreaterThanOrEqual(66);
  expect(errors).toEqual([]);
});
