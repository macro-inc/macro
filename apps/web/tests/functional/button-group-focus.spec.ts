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
