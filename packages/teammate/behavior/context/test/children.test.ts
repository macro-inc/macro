import { describe, expect, test } from 'bun:test';
import {
  anthropicUpstream,
  childEnvironment,
  nativeLibraryPath,
  nativeLibraryPathVariable,
} from '../children.ts';
import { shell } from '../index.ts';
import { timedOut } from '../shell.ts';

const parent = {
  PATH: '/run/current-system/sw/bin',
  HOME: '/home/macro/agent',
  USER: 'macro',
  LANG: 'C.UTF-8',
  TZ: 'UTC',
  DISPLAY: ':1',
  PULSE_SERVER: 'unix:/run/pulse',
  XDG_RUNTIME_DIR: '/run/user/1000',
  DBUS_SESSION_BUS_ADDRESS: 'unix:path=/run/macro-agent/bus',
  GSETTINGS_SCHEMA_DIR: '/nix/store/x-agent-accessibility-settings',
  ACCESSIBILITY_ENABLED: '1',
  MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9223',
  MUPPET_BROWSER_BUSY_DIRECTORY: '/run/macro-agent/browser-busy',
  MACRO_API_KEY: 'mak_secret',
  CREDENTIALS_DIRECTORY: '/run/credentials/macro-agent.service',
  MUPPET_CREDENTIALS_FILE: '/run/credentials/macro-agent.service/agent.env',
  AWS_SECRET_ACCESS_KEY: 'other',
};

describe('childEnvironment', () => {
  test('passes only the baseline, never the parent wholesale', () => {
    expect(childEnvironment(parent)).toEqual({
      PATH: '/run/current-system/sw/bin',
      HOME: '/home/macro/agent',
      USER: 'macro',
      LANG: 'C.UTF-8',
      TZ: 'UTC',
      DISPLAY: ':1',
      PULSE_SERVER: 'unix:/run/pulse',
      XDG_RUNTIME_DIR: '/run/user/1000',
      DBUS_SESSION_BUS_ADDRESS: 'unix:path=/run/macro-agent/bus',
      GSETTINGS_SCHEMA_DIR: '/nix/store/x-agent-accessibility-settings',
      ACCESSIBILITY_ENABLED: '1',
      MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9223',
      MUPPET_BROWSER_BUSY_DIRECTORY: '/run/macro-agent/browser-busy',
    });
  });

  test('adds what the caller asks for, and drops what it unsets', () => {
    expect(
      childEnvironment(
        { PATH: '/bin', DISPLAY: ':1' },
        { GIT_TERMINAL_PROMPT: '0', DISPLAY: undefined }
      )
    ).toEqual({ PATH: '/bin', GIT_TERMINAL_PROMPT: '0' });
  });

  test('passes the forwarded native library path without leaking LD_LIBRARY_PATH', () => {
    const env = childEnvironment({
      PATH: '/bin',
      LD_LIBRARY_PATH: '/nix/store/gcc-lib/lib',
      [nativeLibraryPathVariable]: '/nix/store/gcc-lib/lib',
    });
    expect(env).toEqual({
      PATH: '/bin',
      [nativeLibraryPathVariable]: '/nix/store/gcc-lib/lib',
    });
    expect(
      nativeLibraryPath({ LD_LIBRARY_PATH: '/nix/store/gcc-lib/lib' })
    ).toBe('/nix/store/gcc-lib/lib');
    expect(
      nativeLibraryPath({
        [nativeLibraryPathVariable]: '/nix/store/gcc-lib/lib',
      })
    ).toBe('/nix/store/gcc-lib/lib');
    expect(nativeLibraryPath({ LD_LIBRARY_PATH: '' })).toBeUndefined();
  });
});

describe('anthropicUpstream', () => {
  test('is the gateway and its token, and an enrollment that names none fails loudly', () => {
    expect(
      anthropicUpstream({
        ANTHROPIC_BASE_URL: 'https://egress/brain/anthropic',
        ANTHROPIC_AUTH_TOKEN: 'mak_secret',
      })
    ).toEqual({ url: 'https://egress/brain/anthropic', token: 'mak_secret' });
    expect(() => anthropicUpstream({ MACRO_API_KEY: 'mak_secret' })).toThrow(
      'anthropic_gateway_missing'
    );
  });
});

describe('shell.run', () => {
  test('at its time limit, a process a wrapper started is asked to stop, so it can say so, and the run is 124', async () => {
    // `sh` forks the child here, as bwrap does: a signal to `sh` alone
    // would never reach it, and the child would hold the output open.
    const child = `process.on('SIGTERM', () => { console.log('stopped cleanly'); process.exit(0); }); setInterval(() => undefined, 1000);`;
    const ran = await shell.run(
      ['sh', '-c', `${process.execPath} -e "${child}"; :`],
      { timeoutMs: 3_000 }
    );
    expect(ran.code).toBe(timedOut);
    expect(ran.stdout).toBe('stopped cleanly\n');
  });
});
