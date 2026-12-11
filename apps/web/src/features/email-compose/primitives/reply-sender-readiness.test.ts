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

// When this fails, every From pick within one inbox locks the reply until the
// draft save returns, which takes seconds against Gmail.
it('keeps the reply editable while another address of its inbox saves', async () => {
  const context = createComposeContext();
  context.accounts.inboxes = () => [
    {
      id: 'inbox',
      email_address: 'me@example.com',
      settings: {},
      sendAs: [
        { email_address: 'sales@example.com' },
        { email_address: 'support@example.com' },
      ],
    },
  ];
  const saves: (() => void)[] = [];
  vi.mocked(context.drafts.saveDraft).mockImplementation(
    () =>
      new Promise((resolve) => {
        saves.push(() =>
          resolve({ draftId: 'draft', threadId: 'thread', inboxId: 'inbox' })
        );
      })
  );
  const settle = async () => {
    while (saves.length > 0) {
      for (const resolve of saves.splice(0)) resolve();
      await vi.advanceTimersByTimeAsync(600);
    }
  };
  const composer = mountReplyComposer(context);
  try {
    composer.persistDraftOnSenderSwitch('inbox', 'sales@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(saves).toHaveLength(1);
    expect(composer.editingDisabled()).toBe(false);
    expect(composer.sendActionDisabled()).toBe(false);

    composer.persistDraftOnSenderSwitch('inbox', 'support@example.com');
    expect(composer.form.senderEmail()).toBe('support@example.com');
    composer.edit('Typed after switching');
    await settle();
    const draft = vi.mocked(context.drafts.saveDraft).mock.lastCall?.[0].draft;
    expect(draft?.sender_email).toBe('support@example.com');
    expect(context.notices.feedback.failure).not.toHaveBeenCalled();
  } finally {
    await settle();
    composer.dispose();
  }
});

// When this fails, a failed save of another address of the reply's inbox also
// offers "Retry inbox change", which puts back that older pick after a newer
// one or a send.
it('leaves a failed sender save within the reply inbox to the save notice', async () => {
  const context = createComposeContext();
  context.accounts.inboxes = () => [
    {
      id: 'inbox',
      email_address: 'me@example.com',
      settings: {},
      sendAs: [{ email_address: 'sales@example.com' }],
    },
  ];
  vi.mocked(context.drafts.saveDraft).mockRejectedValue(
    new Error('Gmail is unavailable')
  );
  const composer = mountReplyComposer(context);
  try {
    composer.persistDraftOnSenderSwitch('inbox', 'sales@example.com');
    await vi.advanceTimersByTimeAsync(0);
    expect(context.notices.feedback.failure).toHaveBeenCalledOnce();
    expect(
      vi.mocked(context.notices.feedback.failure).mock.calls[0][1]?.actions
    ).toBeUndefined();
    expect(composer.form.senderEmail()).toBe('sales@example.com');
  } finally {
    composer.dispose();
  }
});
