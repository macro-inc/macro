import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import { ProductIntroduction } from './ProductIntroduction';

afterEach(cleanup);

it('links a marked product and italicizes a marked word', () => {
  const view = render(() => <ProductIntroduction product="Workspace events" />);
  const routines = view.getByRole('link', { name: 'Routines' });
  expect(routines.getAttribute('href')).toBe('/routines');
  expect(view.getByText('unified').tagName).toBe('EM');
  expect(view.container.textContent).not.toMatch(/\[\[|\]\]|\*/);
});

it('leaves an unmarked product name as plain text', () => {
  const view = render(() => <ProductIntroduction product="Email" />);
  expect(view.queryByRole('link', { name: 'Mail' })).toBeNull();
  expect(view.getByText(/Macro Mail/)).toBeTruthy();
});
