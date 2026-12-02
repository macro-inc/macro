import { ImperativeDialogHost } from '@app/components/ui/components/ImperativeDialog';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  start: vi.fn(),
  startOutlook: vi.fn(),
}));

vi.mock('@core/auth', () => ({ updateUserAuth: vi.fn() }));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => false,
}));
vi.mock('@queries/auth', () => ({
  useInitGmailLink: () => ({ mutateAsync: mocks.start }),
}));
vi.mock('@queries/auth/outlook-link', () => ({
  useInitOutlookLink: () => ({ mutateAsync: mocks.startOutlook }),
  fetchEmailConnectionProviders: async () => ({ outlook: true }),
}));
vi.mock('@queries/email/link', () => ({
  invalidateEmailLinks: vi.fn(),
  useEmailLinksQuery: () => ({
    refetch: vi.fn(),
    isPending: false,
    isSuccess: true,
    data: { links: [] },
  }),
}));
vi.mock('./share-conflict', () => ({ requestShareInboxConfirmation: vi.fn() }));

import { useAddInboxFlow } from './index';

afterEach(cleanup);

async function chooserTitleFor(
  options: Parameters<ReturnType<typeof useAddInboxFlow>>[0]
) {
  render(() => <ImperativeDialogHost />);
  const flow = useAddInboxFlow()(options);
  const dialog = await screen.findByRole('dialog');
  const title = within(dialog).getByRole('heading').textContent;
  fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
  await flow;
  return title;
}

it("keeps the universal composer's Connect Google titled for email, though it asks for the calendar too", async () => {
  expect(
    await chooserTitleFor({
      scopes: 'gmail_and_calendar',
      emailAddress: 'me@example.com',
    })
  ).toBe('Connect email');
  expect(mocks.start).not.toHaveBeenCalled();
  expect(mocks.startOutlook).not.toHaveBeenCalled();
});

it('titles the chooser for the calendar when a calendar entry point opens it', async () => {
  expect(
    await chooserTitleFor({ scopes: 'gmail_and_calendar', purpose: 'calendar' })
  ).toBe('Connect calendar');
});
