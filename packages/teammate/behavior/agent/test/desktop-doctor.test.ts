import { expect, test } from 'bun:test';
import { checkDesktop, doctorAttributes } from '../desktop-doctor.ts';

const report = (blockers: string[]) =>
  JSON.stringify({
    platform: { session_type: 'x11' },
    readiness: {
      can_register_mcp_tools: true,
      can_build_accessibility_tree: true,
      can_query_windows: true,
      can_focus_apps: true,
      can_focus_windows: true,
      can_send_development_input: blockers.length === 0,
      can_capture_screenshots: false,
      screenshot_capture_status: 'unverified',
      recommended_next_step: 'ready',
      blockers,
      warnings: ['/home/macro/agent is mentioned here'],
    },
  });

test("a doctor's report is its capabilities and a blocker count, never its text", () => {
  const attributes = doctorAttributes(
    report(['xdotool not found at /run/current-system/sw/bin'])
  );
  expect(attributes).toEqual({
    'computer.desktop_doctor': 'ok',
    'computer.desktop_tree': true,
    'computer.desktop_windows': true,
    'computer.desktop_input': false,
    'computer.desktop_screenshots': 'unverified',
    'computer.desktop_blockers': 1,
  });
  expect(JSON.stringify(attributes)).not.toContain('/');
});

test('output that is not a report is unreadable', () => {
  expect(doctorAttributes('not json')).toEqual({
    'computer.desktop_doctor': 'unreadable',
  });
  expect(doctorAttributes('{"readiness":{}}')).toEqual({
    'computer.desktop_doctor': 'unreadable',
  });
});

const server = {
  'computer-use-linux': {
    command: '/bin/computer-use-linux',
    env: { DISPLAY: ':1' },
  },
};
const noSleep = async () => undefined;

test("the doctor runs as the server would: its environment, the children's sandbox, bounded in time", async () => {
  const runs: unknown[] = [];
  const attributes = await checkDesktop({
    servers: server,
    sandbox: ['bwrap', '--'],
    sleep: noSleep,
    shell: {
      run: async (argv, options) => {
        runs.push({ argv, options });
        return { code: 0, stdout: report([]), stderr: '' };
      },
    },
  });
  expect(runs).toEqual([
    {
      argv: ['bwrap', '--', '/bin/computer-use-linux', 'doctor'],
      options: { env: { DISPLAY: ':1' }, timeoutMs: 20_000 },
    },
  ]);
  expect(attributes['computer.desktop_blockers']).toBe(0);
  expect(attributes['computer.desktop_doctor_runs']).toBe(1);
});

test('a desktop not ready yet is asked once more after a wait', async () => {
  const outputs = [report(['no display yet']), report([])];
  const waits: number[] = [];
  const attributes = await checkDesktop({
    servers: server,
    sandbox: [],
    sleep: async (milliseconds) => {
      waits.push(milliseconds);
    },
    shell: {
      run: async () => ({ code: 0, stdout: outputs.shift() ?? '', stderr: '' }),
    },
  });
  expect(waits).toEqual([10_000]);
  expect(attributes['computer.desktop_blockers']).toBe(0);
  expect(attributes['computer.desktop_doctor_runs']).toBe(2);
});

test('a computer without the desktop server, a doctor that hangs, fails or cannot start, says which', async () => {
  const check = (
    run: () => Promise<{ code: number; stdout: string; stderr: string }>
  ) =>
    checkDesktop({
      servers: server,
      sandbox: [],
      sleep: noSleep,
      shell: { run },
    });
  expect(
    await checkDesktop({
      servers: {},
      sandbox: [],
      sleep: noSleep,
      shell: { run: async () => ({ code: 0, stdout: '', stderr: '' }) },
    })
  ).toEqual({ 'computer.desktop_doctor': 'absent' });
  expect(
    await check(async () => ({ code: 124, stdout: '', stderr: 'hung' }))
  ).toEqual({
    'computer.desktop_doctor': 'timed_out',
    'computer.desktop_doctor_runs': 2,
  });
  expect(
    await check(async () => ({ code: 3, stdout: '', stderr: 'no' }))
  ).toEqual({
    'computer.desktop_doctor': 'failed',
    'computer.desktop_doctor_exit': 3,
    'computer.desktop_doctor_runs': 2,
  });
  expect(
    await check(async () => {
      throw new Error('ENOENT /bin/computer-use-linux');
    })
  ).toEqual({
    'computer.desktop_doctor': 'unrunnable',
    'computer.desktop_doctor_runs': 2,
  });
});

test('a screenshot status outside the known ones makes the report unreadable, so no free text reaches a span', () => {
  expect(
    doctorAttributes(report([]).replace('"unverified"', '"see /var/log/x"'))
  ).toEqual({ 'computer.desktop_doctor': 'unreadable' });
});
