import { expect, test } from 'bun:test';
import { stopFlag, stopReason } from '../../../capabilities/broadcast/stop.ts';
import { refusal } from '../../guard.ts';
import { broadcastStopGuard } from '../broadcast-stop.ts';
import { guards } from '../index.ts';

const call = {
  tool: 'Read',
  input: { file_path: '/w/README.md' },
  cwd: '/w',
  environment: {},
};

test('while stopped every tool call is refused, and none once resumed', () => {
  const flag = stopFlag();
  const guard = broadcastStopGuard(flag);
  expect(guard.check(call)).toBeUndefined();
  flag.set(true);
  expect(guard.check(call)).toBe(stopReason);
  expect(
    guard.check({ ...call, tool: 'mcp__agent__RunCapabilityScript' })
  ).toBe(stopReason);
  flag.set(false);
  expect(guard.check(call)).toBeUndefined();
});

test('it is the first guard, so its reason is the one a stopped run reads', () => {
  expect(guards[0]?.name).toBe('broadcast-stop');
  const flag = stopFlag();
  flag.set(true);
  expect(refusal([broadcastStopGuard(flag), ...guards.slice(1)], call)).toBe(
    `broadcast-stop: ${stopReason}`
  );
});
