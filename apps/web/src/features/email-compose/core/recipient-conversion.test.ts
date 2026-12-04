import { describe, expect, it } from 'vitest';
import { message } from '../../email-message/tests/messages';
import {
  canReplyAll,
  getReplyAllRecipients,
  getReplyRecipientsFromParent,
} from './recipient-conversion';

describe('canReplyAll', () => {
  it('is false when the sender is the only other participant', () => {
    const received = message('one-to-one', {
      from: { email: 'sender@example.com' },
      to: [{ email: 'Viewer@example.com' }],
      cc: [{ email: 'SENDER@example.com' }],
    });

    expect(canReplyAll(received, ['viewer@example.com'])).toBe(false);
  });

  it('is true when another recipient is on To or Cc', () => {
    const toOther = message('to-other', {
      to: [{ email: 'viewer@example.com' }, { email: 'other@example.com' }],
    });
    const ccOther = message('cc-other', {
      cc: [{ email: 'other@example.com' }],
    });

    expect(canReplyAll(toOther, ['viewer@example.com'])).toBe(true);
    expect(canReplyAll(ccOther, ['viewer@example.com'])).toBe(true);
  });

  it('treats send-as aliases as the viewer', () => {
    const toAlias = message('to-alias', {
      to: [{ email: 'viewer@example.com' }],
      cc: [{ email: 'alias@example.com' }],
    });

    expect(
      canReplyAll(toAlias, ['viewer@example.com', 'alias@example.com'])
    ).toBe(false);
  });

  it("is false on the viewer's own message, which Reply already sends to everyone", () => {
    const sent = message('sent', {
      from: { email: 'alias@example.com' },
      to: [{ email: 'one@example.com' }, { email: 'two@example.com' }],
    });

    expect(canReplyAll(sent, ['viewer@example.com', 'alias@example.com'])).toBe(
      false
    );
  });
});

describe('replying to your own message', () => {
  const emails = (recipients: { data: { email: string } }[]) =>
    recipients.map((recipient) => recipient.data.email);

  it('goes back to you when you sent it only to yourself', () => {
    const toSelf = message('to-self', {
      from: { email: 'viewer@example.com' },
      to: [{ email: 'Viewer@example.com' }],
    });

    for (const recipients of [
      getReplyRecipientsFromParent(toSelf, 'viewer@example.com'),
      getReplyAllRecipients(toSelf, 'viewer@example.com'),
    ]) {
      expect(emails(recipients.to)).toEqual(['Viewer@example.com']);
      expect(recipients.cc).toEqual([]);
    }
  });

  it('keeps you on To and the others on Cc when Cc had someone else', () => {
    const toSelfCcOther = message('to-self-cc-other', {
      from: { email: 'alias@example.com' },
      to: [{ email: 'viewer@example.com' }],
      cc: [{ email: 'other@example.com' }],
    });

    const recipients = getReplyRecipientsFromParent(
      toSelfCcOther,
      'viewer@example.com',
      ['alias@example.com']
    );

    expect(emails(recipients.to)).toEqual(['viewer@example.com']);
    expect(emails(recipients.cc)).toEqual(['other@example.com']);
  });

  it('still leaves you out when it also went to someone else', () => {
    const toSelfAndOther = message('to-self-and-other', {
      from: { email: 'viewer@example.com' },
      to: [{ email: 'viewer@example.com' }, { email: 'other@example.com' }],
    });

    const recipients = getReplyRecipientsFromParent(
      toSelfAndOther,
      'viewer@example.com'
    );

    expect(emails(recipients.to)).toEqual(['other@example.com']);
  });
});
