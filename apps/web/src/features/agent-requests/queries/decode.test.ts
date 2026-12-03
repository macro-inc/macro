import { expect, it } from 'vitest';
import {
  decodeAgentRequestPayload,
  decodeCredentialRequestState,
} from './decode';

it('reads a credential request as the timeline stores it', () => {
  expect(
    decodeAgentRequestPayload({
      request_id: 'request-1',
      kind: 'credential',
      need: 'login',
      host: 'github.com',
      purpose: 'Open the deploy dashboard.',
      agent_user_id: 'macro|agent@example.com',
      expires_at: '2026-12-04T12:00:00Z',
      addressed_to: ['macro|owner@example.com'],
    })
  ).toEqual({
    requestId: 'request-1',
    kind: 'credential',
    need: 'login',
    host: 'github.com',
    purpose: 'Open the deploy dashboard.',
    agentUserId: 'macro|agent@example.com',
    expiresAt: '2026-12-04T12:00:00Z',
    addressedTo: ['macro|owner@example.com'],
  });
});

it('leaves requests this client predates to the generic row', () => {
  const approval = {
    request_id: 'request-2',
    kind: 'approval',
    purpose: 'Send the invoice?',
    agent_user_id: 'macro|agent@example.com',
    expires_at: '2026-12-04T12:00:00Z',
    addressed_to: [],
  };
  expect(decodeAgentRequestPayload(approval)).toBeUndefined();
  expect(
    decodeAgentRequestPayload({
      ...approval,
      kind: 'credential',
      need: 'passport',
      host: null,
    })
  ).toBeUndefined();
});

it('reads a request with no host, which the server leaves out', () => {
  expect(
    decodeAgentRequestPayload({
      request_id: 'request-2',
      agent_user_id: 'macro|agent@example.com',
      kind: 'credential',
      need: 'card',
      purpose: 'Buy the domain.',
      expires_at: '2026-12-04T12:00:00Z',
      addressed_to: ['macro|owner@example.com'],
    })?.host
  ).toBeNull();
});

it('reads a live state with nothing answered yet', () => {
  expect(
    decodeCredentialRequestState({
      requestId: 'request-1',
      kind: 'credential',
      need: 'card',
      host: null,
      purpose: 'Buy the domain.',
      agentUserId: 'macro|agent@example.com',
      channelId: 'channel-1',
      status: 'open',
      answeredBy: null,
      answeredAt: null,
      expiresAt: '2026-12-04T12:00:00Z',
      itemId: null,
      canAnswer: true,
    })
  ).toEqual({
    requestId: 'request-1',
    status: 'open',
    answeredBy: null,
    answeredAt: null,
    expiresAt: '2026-12-04T12:00:00Z',
    itemId: null,
    canAnswer: true,
  });
  expect(
    decodeCredentialRequestState({
      requestId: 'request-1',
      status: 'withdrawn',
      answeredBy: null,
      answeredAt: null,
      expiresAt: '2026-12-04T12:00:00Z',
      itemId: null,
      canAnswer: true,
    })
  ).toBeUndefined();
});
