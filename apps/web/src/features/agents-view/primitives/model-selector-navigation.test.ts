import { createRoot } from 'solid-js';
import { expect, it } from 'vitest';
import { createModelSelectorNavigation } from './model-selector-navigation';

function openedPage(model: string, openOnList?: boolean) {
  return createRoot((dispose) => {
    const nav = createModelSelectorNavigation(
      undefined,
      undefined,
      () => model,
      () => openOnList
    );
    nav.changeOpen(true);
    const page = nav.page();
    dispose();
    return page;
  });
}

it('opens on the card unless the host asks for the list or the model is Auto', () => {
  expect(openedPage('anthropic/claude-opus-5-5')).toBe('card');
  expect(openedPage('anthropic/claude-opus-5-5', true)).toBe('list');
  expect(openedPage('auto')).toBe('list');
});
