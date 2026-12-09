import { expect, it } from 'vitest';
import {
  type MessageOperation,
  operationDescription,
} from './message-operation';

const refused = (change: Partial<MessageOperation> = {}): MessageOperation => ({
  state: 'FAILED',
  issue: 'SEND_REJECTED',
  revision: '17',
  ...change,
});

it('explains each refusal reason differently, and still explains a refusal without one', () => {
  const descriptions = [
    operationDescription(
      refused({ sendRejectionReason: 'CONNECTION_UNAVAILABLE' })
    ),
    operationDescription(refused({ sendRejectionReason: 'PROVIDER_REJECTED' })),
    operationDescription(refused()),
  ];

  expect(descriptions.every(Boolean)).toBe(true);
  expect(new Set(descriptions).size).toBe(3);
});

it('names the refused recipient only from the loaded message', () => {
  const operation = refused({
    sendRejectionReason: 'PROVIDER_REJECTED',
    sendRefusal: {
      phase: 'recipient',
      recipient_index: 1,
      reply_class: 'permanent',
    },
  });

  expect(
    operationDescription(operation, [
      'accepted@example.com',
      'refused@example.com',
    ])
  ).toContain('refused@example.com');
  expect(
    operationDescription(operation, [
      'accepted@example.com',
      'refused@example.com',
    ])
  ).not.toContain('accepted@example.com');
  expect(operationDescription(operation)).not.toContain('@');
});

it('does not describe an unconfirmed send as one that was never submitted', () => {
  expect(
    operationDescription({
      state: 'UNCERTAIN',
      issue: 'SEND_UNKNOWN',
      revision: '9',
    })
  ).not.toBe(operationDescription(refused()));
});
