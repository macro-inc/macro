import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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

  describe('handoff between skeletons', () => {
    beforeEach(() => {
      vi.useFakeTimers();
      // Close any handoff window left by an earlier test.
      vi.advanceTimersByTime(1000);
    });

    afterEach(() => {
      cleanup();
      vi.useRealTimers();
    });

    const reveal = (label: string) =>
      screen.getByRole('status', { name: label }).dataset.reveal;

    it('delays a skeleton that replaces nothing', () => {
      render(() => <Skeleton.Pane label="Loading" />);

      expect(reveal('Loading')).toBe('delayed');
    });

    it('shows a skeleton at once while another shown skeleton is mounted', () => {
      const [second, setSecond] = createSignal(false);
      render(() => (
        <>
          <Skeleton.Pane label="Loading block" />
          <Show when={second()}>
            <Skeleton.Pane label="Loading document" />
          </Show>
        </>
      ));
      vi.advanceTimersByTime(150);
      setSecond(true);

      expect(reveal('Loading document')).toBe('instant');
    });

    it('shows a skeleton at once just after a shown one unmounts, not later', () => {
      const [phase, setPhase] = createSignal<'code' | 'data' | 'none'>('code');
      render(() => (
        <>
          <Show when={phase() === 'code'}>
            <Skeleton.Pane label="Loading code" />
          </Show>
          <Show when={phase() === 'data'}>
            <Skeleton.Pane label="Loading data" />
          </Show>
        </>
      ));
      vi.advanceTimersByTime(150);
      setPhase('none');
      vi.advanceTimersByTime(50);
      setPhase('data');
      expect(reveal('Loading data')).toBe('instant');

      setPhase('none');
      vi.advanceTimersByTime(150);
      setPhase('data');
      expect(reveal('Loading data')).toBe('delayed');
    });

    it('does not hand off from a skeleton that unmounted before it showed', () => {
      const [phase, setPhase] = createSignal<'code' | 'data'>('code');
      render(() => (
        <Show
          when={phase() === 'data'}
          fallback={<Skeleton.Pane label="Loading code" />}
        >
          <Skeleton.Pane label="Loading data" />
        </Show>
      ));
      vi.advanceTimersByTime(50);
      setPhase('data');

      expect(reveal('Loading data')).toBe('delayed');
    });
  });
});
