import { describe, expect, it } from 'vitest';
import { aliasSignature, signatureAliases } from './signature-aliases';

const saved = [
  { email_address: 'sales@example.com', signature: '<p>Sales</p>' },
  { email_address: 'old@example.com', signature: '<p>Old</p>' },
];

describe('aliases listed under an inbox signature', () => {
  it('lists the inbox send-as aliases without its own address', () => {
    expect(
      signatureAliases(
        'Me@Example.com',
        [
          { email_address: 'me@example.com' },
          { email_address: 'Support@Example.com' },
          { email_address: 'sales@example.com' },
          { email_address: 'support@example.com' },
        ],
        saved
      )
    ).toEqual(['sales@example.com', 'support@example.com']);
  });

  it.each([undefined, null])(
    'keeps aliases with a saved signature while send-as is %s',
    (sendAs) => {
      expect(signatureAliases('me@example.com', sendAs, saved)).toEqual([
        'old@example.com',
        'sales@example.com',
      ]);
    }
  );

  it('lists no aliases for an inbox that has none', () => {
    expect(
      signatureAliases(
        'me@example.com',
        [{ email_address: 'me@example.com' }],
        []
      )
    ).toEqual([]);
  });

  it('reads an alias signature, empty when it sends the inbox one', () => {
    expect(aliasSignature(saved, 'sales@example.com')).toBe('<p>Sales</p>');
    expect(aliasSignature(saved, 'support@example.com')).toBe('');
    expect(aliasSignature(undefined, 'sales@example.com')).toBe('');
  });
});
