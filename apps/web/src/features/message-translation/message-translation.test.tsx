import { render, screen, waitFor } from '@solidjs/testing-library';
import { ok } from 'neverthrow';
import type { JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EmailHtmlTranslation } from './message-translation';

const boundary = vi.hoisted(() => ({
  enabled: false,
  detect: vi.fn(async () => false),
  translate: vi.fn(async () => ok(['Hello'])),
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  ShowFeatureFlag: (props: {
    children: JSX.Element;
    fallback?: JSX.Element;
  }) => (boundary.enabled ? props.children : props.fallback),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|user@example.com',
}));
vi.mock('@queries/auth/account-scope', () => ({
  captureQueryAccount: (userId: string) => ({ userId, session: 1 }),
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({ StaticMarkdown: () => null })
);
vi.mock('./queries/detect-language', () => ({
  detectSameLanguage: boundary.detect,
}));
vi.mock('./queries/translate-segments', () => ({
  translateSegments: boundary.translate,
}));

afterEach(() => {
  boundary.enabled = false;
  vi.clearAllMocks();
});

describe('translation rollout boundary', () => {
  it('does not load detection, translate, or alter the body with the flag off', () => {
    const root = document.createElement('div').attachShadow({ mode: 'open' });
    root.innerHTML = '<p>Bonjour</p>';
    render(() => <EmailHtmlTranslation root={() => root} />);
    expect(screen.queryByRole('button', { name: 'Translate' })).toBeNull();
    expect(boundary.detect).not.toHaveBeenCalled();
    expect(boundary.translate).not.toHaveBeenCalled();
    expect(root.innerHTML).toBe('<p>Bonjour</p>');
  });

  it('enables detection and the control only after opting in', async () => {
    boundary.enabled = true;
    const root = document.createElement('div').attachShadow({ mode: 'open' });
    root.innerHTML = '<p>Bonjour</p>';
    render(() => <EmailHtmlTranslation root={() => root} />);
    await waitFor(() =>
      expect(boundary.detect).toHaveBeenCalledWith('Bonjour', 'en')
    );
    expect(screen.getByRole('button', { name: 'Translate' })).toBeTruthy();
    expect(boundary.translate).not.toHaveBeenCalled();
  });
});
