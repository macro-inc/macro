import { render } from '@solidjs/testing-library';
import type { ButtonProps } from '@ui';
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

afterEach(() => vi.restoreAllMocks());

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
