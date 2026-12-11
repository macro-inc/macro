import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HeaderActionButton } from './HeaderActionButton';

let labelShown = true;

/** jsdom lays nothing out: the label is 60px wide while shown and has no box once a narrow header hides it. */
function layOut(label: HTMLElement) {
  const width = () => (labelShown ? 60 : 0);
  for (const key of ['offsetWidth', 'clientWidth', 'scrollWidth'] as const) {
    Object.defineProperty(label, key, { configurable: true, get: width });
  }
  const rect = label.getBoundingClientRect();
  label.getClientRects = () => {
    const rects = labelShown ? [rect] : [];
    return Object.assign(rects, {
      item: (index: number) => rects[index] ?? null,
    });
  };
}

beforeEach(() => {
  labelShown = true;
  vi.stubEnv('MODE', 'production');
});

afterEach(() => {
  cleanup();
  vi.unstubAllEnvs();
});

describe('HeaderActionButton', () => {
  it('names itself in a tooltip once its label hides, even after the label changed while shown', () => {
    const [label, setLabel] = createSignal('Share');
    const { container } = render(() => (
      <HeaderActionButton label={label()} icon={<span />} onClick={() => {}} />
    ));
    const labelElement = container.querySelector<HTMLElement>(
      '[data-header-action-label]'
    );
    if (!labelElement) throw new Error('label not rendered');
    layOut(labelElement);
    const button = screen.getByRole('button', { name: 'Share' });

    fireEvent.focus(button);
    expect(screen.queryByRole('tooltip')).toBeNull();
    fireEvent.blur(button);

    setLabel('Share link');
    labelShown = false;
    fireEvent.focus(button);
    expect(screen.getByRole('tooltip').textContent).toContain('Share link');
  });
});
