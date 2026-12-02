import { fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import { createFindBarController } from './createFindBarController';
import { FindBar, useFindBarField } from './FindBar';

const controller = () =>
  createRoot(() =>
    createFindBarController(() => ({
      results: () => [],
      isFetching: () => false,
      navigate: () => {},
    }))
  );

function CustomField() {
  const { controller, keys } = useFindBarField();
  return (
    <input
      aria-label="Custom find"
      value={controller.query()}
      onInput={(event) => controller.setQuery(event.currentTarget.value)}
      onKeyDown={(event) => {
        if (event.key === 'Escape') keys.escape();
      }}
    />
  );
}

// A surface's own layout (find in a channel) renders its parts and field
// beneath the bar's context, once.
it('renders a custom layout with the bar’s parts and the surface’s field', () => {
  const bar = controller();
  const mounted = vi.fn();
  function Counted() {
    mounted();
    return <CustomField />;
  }
  render(() => (
    <FindBar controller={bar}>
      <FindBar.SubmitButton />
      <Counted />
      <FindBar.CloseButton />
    </FindBar>
  ));
  expect(screen.getByRole('button', { name: 'Search' })).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Close find bar' })).toBeTruthy();
  expect(mounted).toHaveBeenCalledTimes(1);

  const field = screen.getByRole('textbox', { name: 'Custom find' });
  fireEvent.input(field, { target: { value: 'from:me' } });
  expect(bar.query()).toBe('from:me');
});

it('falls back to its own input without a custom layout', () => {
  render(() => <FindBar controller={controller()} />);
  expect(screen.getByPlaceholderText('Find')).toBeTruthy();
});
