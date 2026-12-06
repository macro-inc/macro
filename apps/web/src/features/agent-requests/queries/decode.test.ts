import { expect, it } from 'vitest';
import {
  decodeAgentRequestPayload,
  decodeApprovalRequestState,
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
  const choice = {
    request_id: 'request-2',
    kind: 'choice',
    purpose: 'Which plan?',
    agent_user_id: 'macro|agent@example.com',
    expires_at: '2026-12-04T12:00:00Z',
    addressed_to: [],
  };
  expect(decodeAgentRequestPayload(choice)).toBeUndefined();
  expect(
    decodeAgentRequestPayload({ ...choice, kind: 'approval', danger: 'nuke' })
  ).toBeUndefined();
  expect(
    decodeAgentRequestPayload({
      ...choice,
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
    })
  ).toMatchObject({ kind: 'credential', host: null });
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

const APPROVAL = {
  request_id: 'request-3',
  kind: 'approval',
  danger: 'payment',
  screenshot: { file_id: 'file-1', width: 1280, height: 800 },
  purpose: 'Pay the $120 renewal now?',
  agent_user_id: 'macro|agent@example.com',
  expires_at: '2026-12-04T12:00:00Z',
  addressed_to: ['macro|owner@example.com'],
};

it('reads an approval request with its screenshot', () => {
  expect(decodeAgentRequestPayload(APPROVAL)).toEqual({
    requestId: 'request-3',
    kind: 'approval',
    danger: 'payment',
    screenshot: { fileId: 'file-1', width: 1280, height: 800 },
    purpose: 'Pay the $120 renewal now?',
    agentUserId: 'macro|agent@example.com',
    expiresAt: '2026-12-04T12:00:00Z',
    addressedTo: ['macro|owner@example.com'],
  });
  expect(
    decodeAgentRequestPayload({ ...APPROVAL, screenshot: null })
  ).toMatchObject({ kind: 'approval', screenshot: null });
  expect(
    decodeAgentRequestPayload({ ...APPROVAL, danger: 'contact_outsider' })
  ).toMatchObject({ kind: 'approval', danger: 'contact_outsider' });
});

it('drops an approval whose screenshot has no size, since its card could not reserve the room', () => {
  expect(
    decodeAgentRequestPayload({
      ...APPROVAL,
      screenshot: { file_id: 'file-1', width: 0, height: 800 },
    })
  ).toBeUndefined();
});

it('reads an approval state, which names no request, and refuses an unknown status', () => {
  const body = {
    status: 'approved',
    answeredBy: 'macro|owner@example.com',
    answeredAt: '2026-12-04T11:00:00Z',
    expiresAt: '2026-12-04T12:00:00Z',
    canAnswer: false,
  };
  expect(decodeApprovalRequestState(body, 'request-3')).toEqual({
    requestId: 'request-3',
    ...body,
  });
  expect(
    decodeApprovalRequestState({ ...body, status: 'answered' }, 'request-3')
  ).toBeUndefined();
});
