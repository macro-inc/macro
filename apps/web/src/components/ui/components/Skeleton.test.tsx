import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Skeleton } from './Skeleton';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe('Skeleton', () => {
  it('announces one busy status named by its label, with decorative atoms', () => {
    render(() => (
      <Skeleton.Root label="Loading emails">
        <Skeleton.Line />
        <Skeleton.Circle />
        <Skeleton.Box />
      </Skeleton.Root>
    ));

    const status = screen.getByRole('status', { name: 'Loading emails' });
    expect(status.getAttribute('aria-busy')).toBe('true');
    expect(status.textContent).toBe('Loading emails');
    const atoms = status.querySelectorAll('[aria-hidden="true"]');
    expect(atoms.length).toBe(3);
  });

  it('keeps one live region when presets and Roots nest', () => {
    render(() => (
      <Skeleton.Root label="Loading agent session">
        <Skeleton.List label="Loading messages" variant="message" count={2} />
        <Skeleton.Root label="Loading composer">
          <Skeleton.Box />
        </Skeleton.Root>
      </Skeleton.Root>
    ));

    expect(screen.getAllByRole('status').map((s) => s.ariaLabel)).toEqual([
      'Loading agent session',
    ]);
  });

  it('opens its own Root for a standalone preset', () => {
    render(() => <Skeleton.Pane label="Loading" delay={0} />);

    expect(screen.getByRole('status', { name: 'Loading' })).toBeTruthy();
  });

  it('reports an atom rendered outside a Root in development', () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    render(() => <Skeleton.Line />);

    expect(error).toHaveBeenCalledWith(
      expect.stringContaining('Skeleton.Line renders outside a Skeleton.Root')
    );
  });

  it('reports a standalone preset without a label in development', () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    render(() => <Skeleton.Chip />);

    expect(error).toHaveBeenCalledWith(
      expect.stringContaining('Skeleton.Chip needs a label')
    );
  });
});
