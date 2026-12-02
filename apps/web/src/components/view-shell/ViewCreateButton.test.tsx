import { cleanup, render, screen } from '@solidjs/testing-library';
import type { ButtonProps } from '@ui';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { ViewCreateButton } from './ViewCreateButton';

const captured: { props?: ButtonProps } = {};

// The real Button reads `tooltip` from Tooltip event handlers, which run
// outside any reactive root; capture the props to read them the same way.
vi.mock('@ui', async () => ({
  ...(await import('../ui/utils/classname')),
  Button: (props: ButtonProps) => {
    captured.props = props;
    return <button aria-label={props['aria-label']}>{props.children}</button>;
  },
}));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it.each([
  ['toolbar', undefined],
  ['sidebar', 'Create'],
] as const)(
  'reads the %s tooltip outside a root without creating computations',
  (presentation, tooltip) => {
    render(() => (
      <ViewCreateButton
        presentation={presentation}
        tooltip={tooltip}
        aria-label="New task"
      />
    ));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    const value = captured.props?.tooltip;

    expect(value).toBe(tooltip ?? 'New task');
    expect(warn).not.toHaveBeenCalled();
  }
);

it('lets a measured header control the New label independently of container breakpoints', () => {
  const [iconOnly, setIconOnly] = createSignal(false);
  render(() => (
    <ViewCreateButton iconOnly={iconOnly()} menu aria-label="Create item" />
  ));
  const button = screen.getByRole('button', { name: 'Create item' });
  expect(button.textContent).toBe('New');
  expect(captured.props?.size).toBe('md');
  expect(captured.props?.class).not.toContain('@max-[600px]');

  setIconOnly(true);
  expect(button.textContent).toBe('');
  expect(captured.props?.size).toBe('icon-md');

  setIconOnly(false);
  expect(button.textContent).toBe('New');
  expect(captured.props?.size).toBe('md');
});
