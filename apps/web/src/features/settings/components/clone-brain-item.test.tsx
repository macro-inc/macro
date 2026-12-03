import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  mint: vi.fn(),
  write: vi.fn(),
}));

vi.mock('@queries/team-agents/clone-brain', () => ({
  mintCloneToken: mocks.mint,
}));

import { TeamAgentMenu } from '../views/team-member-menu';

const AGENT = { userId: 'macro|ada-1@agents.macro.invalid', name: 'Ada' };
const TOKEN = 'mct_secret';
// Built, not written out: a URL with a password reads as an email.
const URL = `https://x:${TOKEN}@gateway.macro.com/agent-git/ada.git`;

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  mocks.mint.mockReset();
  mocks.write.mockReset();
  // jsdom has no ClipboardItem: the item falls back to writeText.
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: mocks.write },
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

async function openMenu() {
  render(() => <TeamAgentMenu name="Ada" cloneBrain={AGENT} />);
  fireEvent.keyDown(screen.getByRole('button', { name: /ada/i }), {
    key: 'Enter',
  });
  return await screen.findByRole('menuitem', { name: 'Clone brain' });
}

it('copies the clone command and says, in the open menu, how long it works', async () => {
  mocks.mint.mockResolvedValue({
    cloneUrl: URL,
    expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
    expiresInSeconds: 600,
  });
  mocks.write.mockResolvedValue(undefined);

  fireEvent.keyDown(await openMenu(), { key: 'Enter' });

  expect(
    await screen.findByRole('menuitem', { name: 'Copied · expires in 10 min' })
  ).toBeTruthy();
  expect(mocks.mint).toHaveBeenCalledWith(AGENT.userId);
  expect(mocks.write).toHaveBeenCalledWith(`git clone ${URL} ada-brain`);

  // The minutes count down, and the item forgets the token once it expires.
  await vi.advanceTimersByTimeAsync(3 * 60_000);
  expect(
    await screen.findByRole('menuitem', { name: 'Copied · expires in 7 min' })
  ).toBeTruthy();
  await vi.advanceTimersByTimeAsync(7 * 60_000);
  expect(
    await screen.findByRole('menuitem', { name: 'Clone brain' })
  ).toBeTruthy();
});

it('says it could not copy when minting fails, and copies on the next try', async () => {
  mocks.mint.mockRejectedValueOnce(new Error('NOT_FOUND'));
  mocks.write.mockImplementation(async (text: Promise<string> | string) => {
    await text;
  });

  fireEvent.keyDown(await openMenu(), { key: 'Enter' });
  expect(
    await screen.findByRole('menuitem', { name: "Couldn't copy. Try again" })
  ).toBeTruthy();

  mocks.mint.mockResolvedValue({
    cloneUrl: URL,
    expiresAt: new Date(Date.now() + 10 * 60_000).toISOString(),
    expiresInSeconds: 600,
  });
  fireEvent.keyDown(
    screen.getByRole('menuitem', { name: "Couldn't copy. Try again" }),
    { key: 'Enter' }
  );
  await waitFor(() =>
    expect(
      screen.getByRole('menuitem', { name: 'Copied · expires in 10 min' })
    ).toBeTruthy()
  );
});

it('is not offered without cloneBrain', () => {
  render(() => <TeamAgentMenu name="Ada" />);
  expect(screen.queryByRole('button')).toBeNull();
});

it('holds the width of its widest label, so the menu keeps its width when it copies', async () => {
  const item = await openMenu();

  const held = Array.from(
    item.querySelectorAll('[aria-hidden="true"]'),
    (label) => label.textContent
  );
  expect(held).toContain('Copied · expires in 99 min');
  expect(held).toContain("Couldn't copy. Try again");
});
