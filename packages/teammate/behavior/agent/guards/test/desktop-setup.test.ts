import { expect, test } from 'bun:test';
import { desktopServer } from '../../computer.ts';
import { refusal } from '../../guard.ts';
import { changesDesktopSetup, desktopSetupReason } from '../desktop-setup.ts';
import { guards } from '../index.ts';

const call = (tool: string) =>
  changesDesktopSetup({ tool, input: {}, cwd: '/agent', environment: {} });
const desktop = (action: string) => `mcp__${desktopServer}__${action}`;

test("the desktop server's setup tools are refused: the image set the desktop up", () => {
  expect(call(desktop('setup_accessibility'))).toBe(desktopSetupReason);
  expect(call(desktop('setup_window_targeting'))).toBe(desktopSetupReason);
});

test('every other desktop tool, and a setup-named tool elsewhere, is let by', () => {
  for (const action of ['screenshot', 'click', 'type_text', 'doctor'])
    expect(call(desktop(action))).toBeUndefined();
  expect(call('mcp__other__setup_accessibility')).toBeUndefined();
  expect(call('bash')).toBeUndefined();
});

test('it is one of the guards every tool call is held to', () => {
  expect(
    refusal(guards, {
      tool: desktop('setup_accessibility'),
      input: {},
      cwd: '/agent',
      environment: {},
    })
  ).toBe(`desktop-setup: ${desktopSetupReason}`);
});
