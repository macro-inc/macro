/**
 * @vitest-environment jsdom
 */

import { render, screen } from '@solidjs/testing-library';
import { For, Show } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { useLabelFilterGroup } from './use-label-filter-group';

const HOME_PHOTO = 'https://static.example/inbox-photos/home.png';

const LINKS = [
  { id: 'work', email_address: 'sam@acme.example', provider: 'GMAIL' },
  {
    id: 'home',
    email_address: 'sam@home.example',
    provider: 'GMAIL',
    photo_url: HOME_PHOTO,
  },
];

vi.mock('@core/context/emailLinks', () => ({
  useEmailLinksContext: () => ({ links: () => LINKS }),
}));
vi.mock('@queries/email/label-names', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('@queries/email/label-names')>();
  return {
    ...actual,
    useEmailInboxLabels: () => () =>
      actual.inboxLabelsOf(
        [
          { id: 'board', linkId: 'work', name: 'Board' },
          { id: 'travel', linkId: 'home', name: 'Travel' },
        ],
        LINKS
      ),
  };
});
// Neither address has a Macro profile picture.
vi.mock('@core/signal/profilePicture', () => ({
  useProfilePictureUrl: () => [() => '', {}],
}));
vi.mock('@core/util/open-direct-message', () => ({
  useOpenDirectMessage: () => async () => {},
}));

function LabelOptions() {
  const group = useLabelFilterGroup();
  return (
    <Show when={group()}>
      {(labels) => (
        <For each={labels().options}>
          {(option) => <div data-testid={option.label}>{option.icon?.()}</div>}
        </For>
      )}
    </Show>
  );
}

describe('useLabelFilterGroup', () => {
  it("marks each inbox's labels with its own account photo, as the account picker does", () => {
    render(() => <LabelOptions />);

    const avatar = screen.getByTestId('Travel').querySelector('img');
    expect(avatar?.getAttribute('src')?.startsWith(HOME_PHOTO)).toBe(true);
  });
});
