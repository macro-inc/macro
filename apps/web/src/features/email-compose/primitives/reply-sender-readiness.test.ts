import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { mountReplyComposer } from '../tests/reply';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it('waits for sender discovery even when the thread inbox ID is already known', async () => {
  const [loaded, setLoaded] = createSignal(false);
  const context = createComposeContext();
  context.accounts.loading = () => !loaded();
  context.accounts.inboxes = () =>
    loaded()
      ? [
          {
            id: 'inbox',
            email_address: 'me@example.com',
            settings: {},
            sendAs: [{ email_address: 'resident@example.com' }],
          },
        ]
      : [];
  const parent = message('parent', {
    link_id: 'inbox',
    from: { email: 'customer@example.com' },
    to: [{ email: 'resident@example.com' }],
  });
  const composer = mountReplyComposer(context, () => parent);
  try {
    await composer.sendEmail();
    expect(context.delivery.sendMessage).not.toHaveBeenCalled();
    expect(context.notices.feedback.alert).toHaveBeenCalledWith(
      'Loading email sender addresses...'
    );
    setLoaded(true);
    await composer.sendEmail();
    expect(context.delivery.sendMessage).toHaveBeenCalledWith(
      expect.objectContaining({
        inboxId: 'inbox',
        message: expect.objectContaining({
          sender_email: 'resident@example.com',
        }),
      })
    );
  } finally {
    composer.dispose();
  }
});

it('refuses Send without recipients and says so under To until someone is added', async () => {
  const context = createComposeContext();
  const parent = message('parent', {
    link_id: 'inbox',
    from: { email: 'customer@example.com' },
    to: [{ email: 'me@example.com' }],
  });
  const composer = mountReplyComposer(context, () => parent);
  try {
    const sender = composer.form.recipients().to;
    composer.form.setRecipients('to', []);

    expect(composer.recipientError()).toBeUndefined();
    await composer.sendEmail();
    expect(context.delivery.sendMessage).not.toHaveBeenCalled();
    expect(composer.recipients.showExpandedRecipients()).toBe(true);
    expect(composer.recipientError()).toBe(
      'Please select at least one recipient'
    );
    expect(composer.sendActionDisabled()).toBe(false);

    composer.form.setRecipients('to', sender);
    expect(composer.recipientError()).toBeUndefined();
    await composer.sendEmail();
    expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
    expect(composer.recipientError()).toBeUndefined();
  } finally {
    composer.dispose();
  }
});
