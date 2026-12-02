import { CURSOR_BOT_PRINCIPAL_ID } from '@core/constant/cursorAgent';
import { cleanup, render, screen } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { UserMention } from './UserMention';

vi.mock('@queries/bots/profiles', () => ({
  useBotProfile: () => ({ isSuccess: true, data: { name: 'Grok Build' } }),
}));
vi.mock('@queries/gate', () => ({
  queryReadyGate: (query: { isSuccess: boolean }) => query.isSuccess,
}));
vi.mock('@core/component/UserCardTrigger', () => ({
  UserCardTrigger: (props: {
    trigger: JSX.Element;
    user: { displayName: string };
  }) => <span data-card-name={props.user.displayName}>{props.trigger}</span>,
}));

afterEach(cleanup);

it('shows a Grok Build mention as @build, even one written as Cursor', () => {
  render(() => (
    <UserMention
      key="node-1"
      userId={CURSOR_BOT_PRINCIPAL_ID}
      email="Cursor"
      displayName="Cursor"
      theme={{}}
    />
  ));
  const chip = screen.getByText('@build');
  expect(chip).toBeTruthy();
  expect(chip.closest('[data-card-name]')?.getAttribute('data-card-name')).toBe(
    'Grok Build'
  );
});
