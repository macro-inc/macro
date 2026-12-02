import { ImperativeDialogHost } from '@app/components/ui/components/ImperativeDialog';
import type { ConsentScopes } from '@service-auth/client';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { selectEmailProvider } from './ProviderDialog';

vi.mock('@queries/auth/outlook-link', () => ({
  fetchEmailConnectionProviders: async () => ({ outlook: true }),
}));

afterEach(cleanup);

it.each<[ConsentScopes | undefined, string]>([
  [undefined, 'Connect email'],
  ['gmail', 'Connect email'],
  ['gmail_and_calendar', 'Connect calendar'],
  ['calendar', 'Connect calendar'],
])('names the chooser for what %s consent connects', async (scopes, title) => {
  render(() => <ImperativeDialogHost />);
  const choice = selectEmailProvider(null, scopes);
  const dialog = await screen.findByRole('dialog', { name: title });
  expect(
    within(dialog).getByText(
      "Macro connects an account's email and calendar together, so keep the email permissions checked on the provider's screen."
    )
  ).toBeTruthy();
  fireEvent.click(within(dialog).getByRole('button', { name: /Outlook/ }));
  expect(await choice).toBe('OUTLOOK');
});
