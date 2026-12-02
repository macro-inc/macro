import { describe, expect, test } from 'bun:test';
import { anthropicUpstream, childEnvironment } from '../children.ts';

const parent = {
  PATH: '/run/current-system/sw/bin',
  HOME: '/home/macro/agent',
  LANG: 'C.UTF-8',
  TZ: 'UTC',
  DISPLAY: ':1',
  PULSE_SERVER: 'unix:/run/pulse',
  XDG_RUNTIME_DIR: '/run/user/1000',
  DBUS_SESSION_BUS_ADDRESS: 'unix:path=/run/macro-agent/bus',
  GSETTINGS_SCHEMA_DIR: '/nix/store/x-agent-accessibility-settings',
  ACCESSIBILITY_ENABLED: '1',
  MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9223',
  BUN_RUNTIME_TRANSPILER_CACHE_PATH:
    '/nix/store/x-agent-runtime/transpiler-cache',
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
      LANG: 'C.UTF-8',
      TZ: 'UTC',
      DISPLAY: ':1',
      PULSE_SERVER: 'unix:/run/pulse',
      XDG_RUNTIME_DIR: '/run/user/1000',
      DBUS_SESSION_BUS_ADDRESS: 'unix:path=/run/macro-agent/bus',
      GSETTINGS_SCHEMA_DIR: '/nix/store/x-agent-accessibility-settings',
      ACCESSIBILITY_ENABLED: '1',
      MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9223',
      BUN_RUNTIME_TRANSPILER_CACHE_PATH:
        '/nix/store/x-agent-runtime/transpiler-cache',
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
