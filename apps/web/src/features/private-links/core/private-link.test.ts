import { describe, expect, it } from 'vitest';
import {
  isPrivateLinkToken,
  privateLinkPath,
  privateLinkTarget,
  privateLinkUrl,
} from './private-link';

describe('privateLinkTarget', () => {
  it('links a document at its ordinary path', () => {
    expect(
      privateLinkTarget('document', 'doc-1', 'https://macro.com/app/md/doc-1')
    ).toEqual({ entityType: 'document', entityId: 'doc-1', path: '/md/doc-1' });
  });

  it('links an email thread under its storage entity type', () => {
    expect(
      privateLinkTarget(
        'email',
        'thread-1',
        'https://macro.com/app/mail/thread-1'
      )
    ).toEqual({
      entityType: 'email_thread',
      entityId: 'thread-1',
      path: '/mail/thread-1',
    });
  });

  it('keeps a message link query and drops a referral code', () => {
    expect(
      privateLinkTarget(
        'channel_message',
        'channel-1',
        'https://macro.com/app/channel/channel-1?channel_message_id=m1&referral_code=abc'
      )
    ).toEqual({
      entityType: 'channel',
      entityId: 'channel-1',
      path: '/channel/channel-1?channel_message_id=m1',
    });
  });

  it('has none for items a private link cannot be made for', () => {
    expect(
      privateLinkTarget('form', 'form-1', 'https://macro.com/app/form/form-1')
    ).toBeUndefined();
    expect(
      privateLinkTarget(
        'external_chat',
        'c',
        'https://macro.com/app/external/c'
      )
    ).toBeUndefined();
  });

  it('has none for a link outside the app', () => {
    expect(privateLinkPath('https://macro.com/book/me')).toBeUndefined();
    expect(privateLinkPath('not a url')).toBeUndefined();
  });
});

it('builds and recognises private link tokens', () => {
  const token = 'A1b2C3d4E5f6G7h8I9j0Kl';
  expect(isPrivateLinkToken(token)).toBe(true);
  expect(isPrivateLinkToken('short')).toBe(false);
  expect(isPrivateLinkToken(`${token.slice(0, 21)}-`)).toBe(false);
  expect(privateLinkUrl('https://macro.com', token)).toBe(
    `https://macro.com/app/l/${token}`
  );
});
