import { expect, type Locator, test } from '@playwright/test';

const fixture = '/tests/functional/button-group-focus/index.html';

type CornerRadii = {
  tl: number;
  tr: number;
  br: number;
  bl: number;
  outlineStyle: string;
};

async function radii(locator: Locator): Promise<CornerRadii> {
  return locator.evaluate((el) => {
    const cs = getComputedStyle(el);
    return {
      tl: parseFloat(cs.borderTopLeftRadius),
      tr: parseFloat(cs.borderTopRightRadius),
      br: parseFloat(cs.borderBottomRightRadius),
      bl: parseFloat(cs.borderBottomLeftRadius),
      outlineStyle: cs.outlineStyle,
    };
  });
}

test('outer ButtonGroup segments inherit group radius for keyboard focus outlines', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.goto(fixture);

  // Split pill with divider: left rounds left corners, right rounds right corners
  const openProject = page.getByRole('button', { name: 'Open project' });
  const changeProject = page.getByRole('button', { name: 'Change project' });
  await page.keyboard.press('Tab');
  await expect(openProject).toBeFocused();
  const openStyle = await radii(openProject);
  expect(openStyle.outlineStyle).toBe('solid');
  expect(openStyle.tl).toBeGreaterThan(100);
  expect(openStyle.bl).toBeGreaterThan(100);
  expect(openStyle.tr).toBe(0);
  expect(openStyle.br).toBe(0);

  await page.keyboard.press('Tab');
  await expect(changeProject).toBeFocused();
  const changeStyle = await radii(changeProject);
  expect(changeStyle.outlineStyle).toBe('solid');
  expect(changeStyle.tl).toBe(0);
  expect(changeStyle.bl).toBe(0);
  expect(changeStyle.tr).toBeGreaterThan(100);
  expect(changeStyle.br).toBeGreaterThan(100);

  // Wrapper div with tooltips (hidden tooltip portal markers follow each button)
  const share = page.getByRole('button', { name: 'Share', exact: true });
  const copyLink = page.getByRole('button', { name: 'Copy Share Link' });
  await page.keyboard.press('Tab');
  await expect(share).toBeFocused();
  const shareStyle = await radii(share);
  expect(shareStyle.outlineStyle).toBe('solid');
  expect(shareStyle.tl).toBeGreaterThan(100);
  expect(shareStyle.bl).toBeGreaterThan(100);
  expect(shareStyle.tr).toBe(0);
  expect(shareStyle.br).toBe(0);

  await page.keyboard.press('Tab');
  await expect(copyLink).toBeFocused();
  const copyStyle = await radii(copyLink);
  expect(copyStyle.outlineStyle).toBe('solid');
  expect(copyStyle.tl).toBe(0);
  expect(copyStyle.bl).toBe(0);
  expect(copyStyle.tr).toBeGreaterThan(100);
  expect(copyStyle.br).toBeGreaterThan(100);

  // Sole button with tooltip inherits all four corners
  const details = page.getByRole('button', { name: 'Show details' });
  await page.keyboard.press('Tab');
  await expect(details).toBeFocused();
  const detailsStyle = await radii(details);
  expect(detailsStyle.outlineStyle).toBe('solid');
  expect(detailsStyle.tl).toBeGreaterThan(100);
  expect(detailsStyle.tr).toBeGreaterThan(100);
  expect(detailsStyle.br).toBeGreaterThan(100);
  expect(detailsStyle.bl).toBeGreaterThan(100);

  // Trailing Dropdown trigger ignores Dropdown.Content's .hidden sibling
  const slideOptions = page.getByRole('button', { name: 'Slide options' });
  const slideStyle = await radii(slideOptions);
  expect(slideStyle.tl).toBe(0);
  expect(slideStyle.bl).toBe(0);
  expect(slideStyle.tr).toBeGreaterThan(100);
  expect(slideStyle.br).toBeGreaterThan(100);

  // Single-segment Tooltip wrapper rounds only its outer (left) end, not inner (right)
  const sharePr = page.getByRole('button', { name: 'Share PR' });
  const sharePrStyle = await radii(sharePr);
  expect(sharePrStyle.tl).toBeGreaterThan(100);
  expect(sharePrStyle.bl).toBeGreaterThan(100);
  expect(sharePrStyle.tr).toBe(0);
  expect(sharePrStyle.br).toBe(0);

  // InputGroup inside ButtonGroup keeps its own rounded-none
  const groupedInput = page.getByTestId('grouped-input');
  const groupedInputStyle = await radii(groupedInput);
  expect(groupedInputStyle.tl).toBe(0);
  expect(groupedInputStyle.tr).toBe(0);
  expect(groupedInputStyle.br).toBe(0);
  expect(groupedInputStyle.bl).toBe(0);

  // Three-segment group keeps middle corners square
  const middle = page.getByRole('button', { name: 'Middle' });
  const middleStyle = await radii(middle);
  expect(middleStyle.tl).toBe(0);
  expect(middleStyle.tr).toBe(0);
  expect(middleStyle.br).toBe(0);
  expect(middleStyle.bl).toBe(0);

  // Custom rounded-lg group inherits 8px, not pill radius
  const roundedLeft = page.getByRole('button', { name: 'Rounded left' });
  const roundedRight = page.getByRole('button', { name: 'Rounded right' });
  const rlStyle = await radii(roundedLeft);
  expect(rlStyle.tl).toBe(8);
  expect(rlStyle.bl).toBe(8);
  expect(rlStyle.tr).toBe(0);
  expect(rlStyle.br).toBe(0);
  const rrStyle = await radii(roundedRight);
  expect(rrStyle.tl).toBe(0);
  expect(rrStyle.bl).toBe(0);
  expect(rrStyle.tr).toBe(8);
  expect(rrStyle.br).toBe(8);

  // Vertical group inherits top corners on first and bottom corners on last
  const top = page.getByRole('button', { name: 'Top' });
  const bottom = page.getByRole('button', { name: 'Bottom' });
  const topStyle = await radii(top);
  expect(topStyle.tl).toBeGreaterThan(100);
  expect(topStyle.tr).toBeGreaterThan(100);
  expect(topStyle.bl).toBe(0);
  expect(topStyle.br).toBe(0);
  const bottomStyle = await radii(bottom);
  expect(bottomStyle.tl).toBe(0);
  expect(bottomStyle.tr).toBe(0);
  expect(bottomStyle.bl).toBeGreaterThan(100);
  expect(bottomStyle.br).toBeGreaterThan(100);

  // Mouse click does not leave a keyboard focus outline
  await share.click();
  const afterMouseClick = await radii(share);
  expect(afterMouseClick.outlineStyle).toBe('none');

  // Even when :focus-visible is true (e.g. focus returning from a popup's
  // text input), mouse and touch modalities suppress the outline.
  await page.keyboard.press('Tab');
  await expect(copyLink).toBeFocused();
  await expect(
    copyLink.evaluate((el) => el.matches(':focus-visible'))
  ).resolves.toBe(true);

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'mouse';
  });
  expect((await radii(copyLink)).outlineStyle).toBe('none');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'touch';
  });
  expect((await radii(copyLink)).outlineStyle).toBe('none');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'keyboard';
  });
  expect((await radii(copyLink)).outlineStyle).toBe('solid');
});

test('standalone Button and badge triggers gate focus outlines on keyboard modality', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.goto(fixture);

  const readFocusVisuals = (locator: Locator) =>
    locator.evaluate((el) => {
      const cs = getComputedStyle(el);
      return {
        fv: el.matches(':focus-visible'),
        outlineStyle: cs.outlineStyle,
        outlineWidth: cs.outlineWidth,
        outlineOffset: cs.outlineOffset,
        outlineColor: cs.outlineColor,
        boxShadow: cs.boxShadow,
        color: cs.color,
      };
    });

  // Record unfocused baselines for secondary button (muted text) and badge triggers
  const secondary = page.getByRole('button', { name: 'Standalone secondary' });
  const pill = page.getByRole('button', { name: 'Property pill trigger' });
  const violetPill = page.getByRole('button', { name: 'Violet badge trigger' });
  const baselineSecondaryColor = (await readFocusVisuals(secondary)).color;
  const baselinePillShadow = (await readFocusVisuals(pill)).boxShadow;
  const baselineVioletShadow = (await readFocusVisuals(violetPill)).boxShadow;

  // Focus standalone primary with keyboard -> outline shows on keyboard, hides on mouse/touch
  const primary = page.getByRole('button', { name: 'Standalone primary' });
  await primary.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(primary).toBeFocused();

  const kbPrimary = await readFocusVisuals(primary);
  expect(kbPrimary.fv).toBe(true);
  expect(kbPrimary.outlineStyle).toBe('solid');
  expect(kbPrimary.outlineWidth).toBe('2px');
  expect(kbPrimary.outlineOffset).toBe('-2px');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'mouse';
  });
  expect((await readFocusVisuals(primary)).outlineStyle).toBe('none');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'touch';
  });
  expect((await readFocusVisuals(primary)).outlineStyle).toBe('none');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'keyboard';
  });
  expect((await readFocusVisuals(primary)).outlineStyle).toBe('solid');

  // Check secondary, ghost, outline, danger, and value variants
  for (const name of [
    'Standalone secondary',
    'Standalone ghost',
    'Standalone outline',
    'Standalone danger',
    'Standalone value',
  ]) {
    const btn = page.getByRole('button', { name });
    await page.keyboard.press('Tab');
    await expect(btn).toBeFocused();
    expect((await readFocusVisuals(btn)).outlineStyle).toBe('solid');

    await page.evaluate(() => {
      document.documentElement.dataset.modality = 'mouse';
    });
    const mouseState = await readFocusVisuals(btn);
    expect(mouseState.fv).toBe(true);
    expect(mouseState.outlineStyle).toBe('none');
    if (name === 'Standalone secondary') {
      await expect
        .poll(async () => (await readFocusVisuals(btn)).color)
        .toBe(baselineSecondaryColor);
    }

    await page.evaluate(() => {
      document.documentElement.dataset.modality = 'keyboard';
    });
    expect((await readFocusVisuals(btn)).outlineStyle).toBe('solid');
  }

  // Row button that explicitly opts out via keyboard:focus-visible:outline-none stays unoutlined
  const rowNoOutline = page.getByRole('button', {
    name: 'Row without outline',
  });
  await page.keyboard.press('Tab');
  await expect(rowNoOutline).toBeFocused();
  expect((await readFocusVisuals(rowNoOutline)).outlineStyle).toBe('none');

  // Caller accent outline override (CustomizeDock / meeting-page pattern) wins over base edge-focus
  const accentSwatchColor = await page
    .getByTestId('accent-swatch')
    .evaluate((el) => getComputedStyle(el).color);
  const accentOverride = page.getByRole('button', {
    name: 'Accent outline override',
  });
  await page.keyboard.press('Tab');
  await expect(accentOverride).toBeFocused();
  const kbAccent = await readFocusVisuals(accentOverride);
  expect(kbAccent.outlineStyle).toBe('solid');
  expect(kbAccent.outlineWidth).toBe('2px');
  await expect
    .poll(async () => (await readFocusVisuals(accentOverride)).outlineColor)
    .toBe(accentSwatchColor);

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'mouse';
  });
  expect((await readFocusVisuals(accentOverride)).outlineStyle).toBe('none');

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'keyboard';
  });
  await expect
    .poll(async () => (await readFocusVisuals(accentOverride)).outlineColor)
    .toBe(accentSwatchColor);

  // PropertyPill / badgeTriggerClasses: both inset outline and accent ring gate on keyboard
  await page.keyboard.press('Tab');
  await expect(pill).toBeFocused();
  const kbPill = await readFocusVisuals(pill);
  expect(kbPill.outlineStyle).toBe('solid');
  expect(kbPill.boxShadow).not.toBe(baselinePillShadow);

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'mouse';
  });
  const mousePill = await readFocusVisuals(pill);
  expect(mousePill.fv).toBe(true);
  expect(mousePill.outlineStyle).toBe('none');
  expect(mousePill.boxShadow).toBe(baselinePillShadow);

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'touch';
  });
  const touchPill = await readFocusVisuals(pill);
  expect(touchPill.outlineStyle).toBe('none');
  expect(touchPill.boxShadow).toBe(baselinePillShadow);

  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'keyboard';
  });
  expect((await readFocusVisuals(pill)).outlineStyle).toBe('solid');

  // Violet badge trigger gates its ring on keyboard modality too
  await page.keyboard.press('Tab');
  await expect(violetPill).toBeFocused();
  expect((await readFocusVisuals(violetPill)).boxShadow).not.toBe(
    baselineVioletShadow
  );
  await page.evaluate(() => {
    document.documentElement.dataset.modality = 'mouse';
  });
  expect((await readFocusVisuals(violetPill)).boxShadow).toBe(
    baselineVioletShadow
  );
});

test('a key pressed after clicking a Button or badge trigger draws no focus ring', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.goto(fixture);

  const focusVisuals = (name: string) =>
    page.getByRole('button', { name }).evaluate((el) => {
      const cs = getComputedStyle(el);
      return {
        focusVisible: el.matches(':focus-visible'),
        outlineStyle: cs.outlineStyle,
        boxShadow: cs.boxShadow,
      };
    });

  for (const name of [
    'Standalone secondary',
    'Standalone value',
    'Property pill trigger',
  ]) {
    const button = page.getByRole('button', { name });
    const restingShadow = (await focusVisuals(name)).boxShadow;

    await button.click();
    await page.mouse.move(0, 0);
    // Any key, such as a hotkey's modifier, makes the clicked control
    // :focus-visible in Chromium.
    await page.keyboard.press('Shift');
    await expect(button).toBeFocused();
    const afterKey = await focusVisuals(name);
    expect(afterKey.focusVisible).toBe(true);
    expect(afterKey.outlineStyle).toBe('none');
    expect(afterKey.boxShadow).toBe(restingShadow);
  }

  // A key, then switching windows away and back: the return refocuses the
  // clicked control, which is not focus arriving by keyboard.
  const secondary = page.getByRole('button', { name: 'Standalone secondary' });
  await secondary.click();
  await page.keyboard.press('Shift');
  await secondary.evaluate((el) => {
    window.dispatchEvent(new FocusEvent('blur'));
    el.dispatchEvent(new FocusEvent('focusin', { bubbles: true }));
  });
  expect((await focusVisuals('Standalone secondary')).outlineStyle).toBe(
    'none'
  );

  // Moving focus with the keyboard still marks the newly focused control.
  await secondary.click();
  await page.keyboard.press('Tab');
  await expect(
    page.getByRole('button', { name: 'Standalone ghost' })
  ).toBeFocused();
  expect((await focusVisuals('Standalone ghost')).outlineStyle).toBe('solid');
});
