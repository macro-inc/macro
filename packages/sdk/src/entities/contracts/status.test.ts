import { describe, expect, test } from 'bun:test';
import type {
  ContractPacket,
  ContractRecipient,
} from '../../../generated/storage/types.gen';
import { packetStatus } from './status';

const NOW = new Date('2026-11-12T18:00:00Z');

function recipient(overrides: Partial<ContractRecipient>): ContractRecipient {
  return {
    id: '0198a4cc-e138-7670-a308-a6b766602701',
    name: 'Grace Hopper',
    email: 'grace@example.com',
    role: 'signer',
    isSender: false,
    ...overrides,
  };
}

type StatusFields = Parameters<typeof packetStatus>[0];

/** A packet sent on 1 November with a signing window open until 1 December. */
function sent(overrides: Partial<ContractPacket>): StatusFields {
  return {
    recipients: [recipient({})],
    sentAt: '2026-11-01T09:00:00Z',
    expiresAt: '2026-12-01T09:00:00Z',
    ...overrides,
  };
}

describe('packetStatus', () => {
  test('a packet that was never sent is a draft', () => {
    expect(packetStatus({ recipients: [recipient({})] }, NOW)).toBe('draft');
  });

  test('a sent packet nobody signed is sent', () => {
    expect(packetStatus(sent({}), NOW)).toBe('sent');
  });

  test('some signers signed is partially signed, and all is signed', () => {
    const signed = recipient({ signedAt: '2026-11-02T10:00:00Z' });
    const waiting = recipient({ id: 'waiting' });

    expect(packetStatus(sent({ recipients: [signed, waiting] }), NOW)).toBe(
      'partially_signed',
    );
    expect(packetStatus(sent({ recipients: [signed] }), NOW)).toBe('signed');
  });

  test('recipients of a copy do not count as signers', () => {
    const signed = recipient({ signedAt: '2026-11-02T10:00:00Z' });
    const copied = recipient({ id: 'copy', role: 'copy' });

    expect(packetStatus(sent({ recipients: [signed, copied] }), NOW)).toBe(
      'signed',
    );
    expect(packetStatus(sent({ recipients: [copied] }), NOW)).toBe('sent');
  });

  test('one decline outweighs the signatures beside it', () => {
    const signed = recipient({ signedAt: '2026-11-02T10:00:00Z' });
    const declined = recipient({
      id: 'declined',
      declinedAt: '2026-11-03T10:00:00Z',
    });

    expect(packetStatus(sent({ recipients: [signed, declined] }), NOW)).toBe(
      'declined',
    );
  });

  test('a signing window that closed is expired, recorded or not', () => {
    expect(packetStatus(sent({ expiresAt: '2026-11-12T18:00:00Z' }), NOW)).toBe(
      'expired',
    );
    expect(packetStatus(sent({ expiredAt: '2026-11-10T09:00:00Z' }), NOW)).toBe(
      'expired',
    );
    expect(packetStatus(sent({ expiresAt: '2026-11-12T18:00:01Z' }), NOW)).toBe(
      'sent',
    );
  });

  test('a fully signed packet stays signed after its window closes', () => {
    const signed = recipient({ signedAt: '2026-11-02T10:00:00Z' });

    expect(
      packetStatus(
        sent({ recipients: [signed], expiresAt: '2026-11-05T09:00:00Z' }),
        NOW,
      ),
    ).toBe('signed');
  });

  test('marked signed offline reads signed despite a decline or expiry', () => {
    const declined = recipient({ declinedAt: '2026-11-03T10:00:00Z' });

    expect(
      packetStatus(
        sent({
          recipients: [declined],
          expiredAt: '2026-11-10T09:00:00Z',
          statusOverride: {
            status: 'signed',
            tag: 'offline',
            by: 'Ada Lovelace',
            at: '2026-11-11T09:00:00Z',
          },
        }),
        NOW,
      ),
    ).toBe('signed');
  });

  test('a void outweighs everything, a later signature included', () => {
    const signed = recipient({ signedAt: '2026-11-06T10:00:00Z' });

    expect(
      packetStatus(
        sent({
          recipients: [signed],
          voidedAt: '2026-11-05T09:00:00Z',
          statusOverride: {
            status: 'signed',
            tag: 'offline',
            by: 'Ada Lovelace',
            at: '2026-11-04T09:00:00Z',
          },
        }),
        NOW,
      ),
    ).toBe('voided');
  });
});
