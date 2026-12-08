import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HelpMenu } from './help-menu';

vi.mock('@app/features/video-tutorials/primitives/create-support-link', () => ({
  createSupportLink: () => ({ channelId: () => undefined, open: vi.fn() }),
}));

const HIDDEN_KEY = 'macro:pref:sidebar:help-hidden';

beforeEach(() => {
  localStorage.removeItem(HIDDEN_KEY);
  vi.stubGlobal('scrollTo', vi.fn());
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('HelpMenu', () => {
  it('hides the button for good from its last menu item', async () => {
    const { unmount } = render(() => <HelpMenu />);

    fireEvent.keyDown(screen.getByRole('button', { name: 'Help' }), {
      key: 'Enter',
    });

    const items = await screen.findAllByRole('menuitem');
    const hide = items.at(-1);
    expect(hide?.textContent).toBe('Hide this button');
    expect(screen.getByRole('separator')).toBeTruthy();

    fireEvent.keyDown(hide!, { key: 'Enter' });

    expect(screen.queryByRole('button', { name: 'Help' })).toBeNull();
    expect(localStorage.getItem(HIDDEN_KEY)).toBe('true');

    unmount();
    render(() => <HelpMenu />);
    expect(screen.queryByRole('button', { name: 'Help' })).toBeNull();
  });
});
