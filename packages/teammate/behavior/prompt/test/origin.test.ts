import { expect, test } from 'bun:test';
import type { Origin, WakeSource } from '../../agent/origin.ts';
import { originLine, whoWokeYou } from '../origin.ts';

const owner = 'macro|owner@example.com';
const chat = (dm: boolean): WakeSource => ({
  kind: 'chat',
  channelId: 'c',
  channel: 'launch',
  messageIds: ['m'],
  dm,
  mentioned: false,
});

test('every origin has its line', () => {
  const lines = (
    [
      { principal: { kind: 'owner', userId: owner }, source: chat(true) },
      { principal: { kind: 'member', userId: 'macro|a' }, source: chat(false) },
      {
        principal: { kind: 'agent', userId: 'bot|x', onBehalfOf: owner },
        source: chat(false),
      },
      { principal: { kind: 'self' }, source: { kind: 'heartbeat' } },
      {
        principal: { kind: 'self' },
        source: { kind: 'task', taskId: 'later-1' },
        handedBy: {
          principal: { kind: 'owner', userId: owner },
          source: chat(true),
        },
      },
      {
        principal: { kind: 'self' },
        source: { kind: 'task', taskId: 'later-2' },
        legacy: true,
      },
      {
        principal: { kind: 'self' },
        source: { kind: 'schedule', name: 'standup' },
        handedBy: {
          principal: { kind: 'unverified' },
          source: { kind: 'call', callId: 'call-1' },
        },
      },
      {
        principal: { kind: 'self' },
        source: { kind: 'schedule', name: 'old' },
        legacy: true,
      },
      { principal: { kind: 'system' }, source: { kind: 'introduce' } },
      { principal: { kind: 'system' }, source: { kind: 'accessDecided' } },
      {
        principal: { kind: 'unverified' },
        source: { kind: 'other', event: 'mystery' },
      },
    ] satisfies Origin[]
  ).map((origin) => originLine(origin));
  expect(lines).toMatchSnapshot();
});

test('the section names the runtime as its source', () => {
  expect(
    whoWokeYou({
      principal: { kind: 'owner', userId: owner },
      source: chat(true),
    })
  ).toMatchSnapshot();
});
