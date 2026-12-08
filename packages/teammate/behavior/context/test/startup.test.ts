import { describe, expect, test } from 'bun:test';
import { tmpdir } from 'node:os';
import { addresses } from '../addresses.ts';
import { shell } from '../index.ts';
import { output } from '../shell.ts';
import {
  configured,
  exitCodes,
  hiding,
  NotConfigured,
  runFiles,
  startFlushLimitMs,
  startOrExit,
  startup,
} from '../startup.ts';

describe('startup', () => {
  test('a hosted agent reads its credentials from the file it is given', () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/home/macro/agent/workspace',
        MUPPET_CREDENTIALS_FILE:
          '/run/credentials/macro-agent.service/agent.env',
      })
    ).toEqual({
      kind: 'configured',
      value: {
        workspace: '/home/macro/agent/workspace',
        credentials: {
          kind: 'file',
          file: '/run/credentials/macro-agent.service/agent.env',
        },
        mcpServers: {},
        sandbox: [],
        browserEndpoint: 'http://127.0.0.1:9223',
      },
    });
  });

  test("drives the browser the image names, or the computer's default", () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/c',
        MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9333',
      })
    ).toMatchObject({
      kind: 'configured',
      value: { browserEndpoint: 'http://127.0.0.1:9333' },
    });
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/c',
        MUPPET_BROWSER_CDP_URL: '9333',
      })
    ).toEqual({
      kind: 'invalid',
      message: 'MUPPET_BROWSER_CDP_URL is not an http(s) URL',
    });
  });

  test('marks the browser busy where the image watches, and nowhere when it names no place', () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/c',
        MUPPET_BROWSER_BUSY_DIRECTORY: '/run/macro-agent/browser-busy',
      })
    ).toMatchObject({
      kind: 'configured',
      value: { browserBusy: '/run/macro-agent/browser-busy' },
    });
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/c',
        MUPPET_BROWSER_BUSY_DIRECTORY: 'browser-busy',
      })
    ).toEqual({
      kind: 'invalid',
      message: 'MUPPET_BROWSER_BUSY_DIRECTORY is not an absolute path',
    });
  });

  test("the enrollment's credentials file is the only source: asking for SOPS still needs it", () => {
    expect(
      startup({ AGENT_WORKSPACE: '/w', MUPPET_CREDENTIALS: 'sops' })
    ).toEqual({
      kind: 'invalid',
      message: 'MUPPET_CREDENTIALS_FILE is not set',
    });
  });

  test("a script's process reaches Macro through the agent's relay, with names and no values", () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_RELAY_URL: 'http://127.0.0.1:4000',
        MUPPET_RELAY_TOKEN: 'capability',
        MUPPET_CREDENTIAL_NAMES: 'MACRO_API_KEY,OTHER',
      })
    ).toMatchObject({
      kind: 'configured',
      value: {
        credentials: {
          kind: 'relayed',
          url: 'http://127.0.0.1:4000',
          token: 'capability',
          names: ['MACRO_API_KEY', 'OTHER'],
        },
      },
    });
  });

  test("a script's process gets the web app its parent was enrolled with", () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_RELAY_URL: 'http://127.0.0.1:4000',
        MUPPET_RELAY_TOKEN: 'capability',
        MUPPET_WEB_APP_URL: 'http://localhost:3005',
      })
    ).toMatchObject({
      kind: 'configured',
      value: {
        credentials: { kind: 'relayed', webApp: 'http://localhost:3005' },
      },
    });
  });

  test('names the variable that is missing', () => {
    expect(startup({ MUPPET_CREDENTIALS_FILE: '/f' })).toEqual({
      kind: 'invalid',
      message: 'AGENT_WORKSPACE is not set',
    });
    expect(startup({ AGENT_WORKSPACE: '/w' })).toEqual({
      kind: 'invalid',
      message: 'MUPPET_CREDENTIALS_FILE is not set',
    });
    expect(
      startup({ AGENT_WORKSPACE: '/w', MUPPET_RELAY_URL: 'http://127.0.0.1:1' })
    ).toEqual({ kind: 'invalid', message: 'MUPPET_RELAY_TOKEN is not set' });
  });

  test('adds the stdio MCP servers it is given', () => {
    expect(
      startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/f',
        MUPPET_MCP_SERVERS_JSON: JSON.stringify({
          computer: {
            command: '/bin/computer-use-linux',
            args: ['--display', ':1'],
            env: { DISPLAY: ':1' },
          },
          bare: { command: 'bare-mcp' },
        }),
      })
    ).toMatchObject({
      kind: 'configured',
      value: {
        mcpServers: {
          computer: {
            type: 'stdio',
            command: '/bin/computer-use-linux',
            args: ['--display', ':1'],
            env: { DISPLAY: ':1' },
          },
          bare: { type: 'stdio', command: 'bare-mcp' },
        },
      },
    });
  });

  test('refuses MCP servers that are not JSON or the wrong shape', () => {
    for (const json of ['{not json', JSON.stringify({ x: { args: [] } })]) {
      const configured = startup({
        AGENT_WORKSPACE: '/w',
        MUPPET_CREDENTIALS_FILE: '/f',
        MUPPET_MCP_SERVERS_JSON: json,
      });
      expect(configured).toMatchObject({
        kind: 'invalid',
        message: expect.stringContaining('MUPPET_MCP_SERVERS_JSON'),
      });
    }
  });
});

describe('sandbox', () => {
  const hosted = {
    AGENT_WORKSPACE: '/w',
    MUPPET_CREDENTIALS_FILE: '/run/credentials/macro-agent.service/agent.env',
    CREDENTIALS_DIRECTORY: '/run/credentials/macro-agent.service',
  };

  test('under systemd credentials, children run in bubblewrap with the credentials hidden', () => {
    const started = startup(hosted);
    expect(started.kind === 'configured' && started.value.sandbox).toEqual([
      'bwrap',
      '--dev-bind',
      '/',
      '/',
      '--tmpfs',
      '/run/credentials/macro-agent.service',
      '--bind',
      '/w',
      '/w',
      '--bind',
      '/w/state',
      '/w/state',
      '--bind',
      '/w/state/run',
      '/w/state/run',
      '--tmpfs',
      '/w/state/run/account-manager',
      '--bind',
      '/w/.git',
      '/w/.git',
      '--ro-bind',
      '/w/.git/config',
      '/w/.git/config',
      '--ro-bind-try',
      '/w/.git/hooks',
      '/w/.git/hooks',
      '--',
    ]);
  });

  const bwrap = Bun.which('bwrap');
  const usable =
    bwrap !== null &&
    Bun.spawnSync([bwrap, '--dev-bind', '/', '/', '--', 'true']).exitCode === 0;

  test.skipIf(!usable)(
    "a child can't write the checkout's git config or hooks, or move its .git aside, and still commits",
    async () => {
      const root = (
        await output(shell, ['mktemp', '-d', `${tmpdir()}/hiding.XXXXXX`])
      ).trim();
      try {
        const workspace = `${root}/workspace`;
        const credentials = `${root}/credentials`;
        await output(shell, ['mkdir', '-p', credentials]);
        await Bun.write(`${credentials}/agent.env`, 'MACRO_REPO_TOKEN=t\n');
        await output(shell, [
          'mkdir',
          '-p',
          `${workspace}/state/run/account-manager/tokens`,
        ]);
        await Bun.write(
          `${workspace}/state/run/account-manager/tokens/owner.json`,
          '{"token":"mak_secret"}\n'
        );
        await output(shell, ['git', 'init', '-q', '-b', 'main', workspace]);
        const identity = {
          GIT_AUTHOR_NAME: 't',
          GIT_AUTHOR_EMAIL: 't@t',
          GIT_COMMITTER_NAME: 't',
          GIT_COMMITTER_EMAIL: 't@t',
        };
        const child = (script: string) =>
          shell.run([...hiding(credentials, workspace), 'sh', '-c', script], {
            cwd: workspace,
            env: identity,
          });
        const config = await Bun.file(`${workspace}/.git/config`).text();
        for (const script of [
          'echo "[core] fsmonitor = x" >> .git/config',
          'git config core.fsmonitor x',
          'echo x > .git/hooks/pre-commit',
          'mv .git .git-moved',
          `mv ${workspace} ${workspace}-moved`,
          'mv state state-moved',
          'mv state/run state/run-moved',
          'mv state/run/account-manager state/run/account-manager-moved',
          'rmdir state/run/account-manager',
          `cat ${credentials}/agent.env`,
          `cat ${workspace}/state/run/account-manager/tokens/owner.json`,
        ])
          expect((await child(script)).code).not.toBe(0);
        // A token written later on the host remains hidden from sandboxed children.
        await Bun.write(
          `${workspace}/state/run/account-manager/tokens/later.json`,
          '{"token":"mak_later_secret"}\n'
        );
        expect(
          (
            await child(
              `cat ${workspace}/state/run/account-manager/tokens/later.json`
            )
          ).code
        ).not.toBe(0);
        expect(
          (
            await child(
              'mkdir -p state/run/other && echo ok > state/run/other/f && cat state/run/other/f'
            )
          ).code
        ).toBe(0);
        expect(await Bun.file(`${workspace}/.git/config`).text()).toBe(config);
        expect(
          (
            await child(
              'echo hi > f && git add f && git commit -qm f && git branch b && git branch -D b && git rev-parse HEAD'
            )
          ).code
        ).toBe(0);
      } finally {
        await output(shell, ['rm', '-rf', root]);
      }
    }
  );
});

describe('git remote', () => {
  const hosted = {
    AGENT_WORKSPACE: '/w',
    MUPPET_CREDENTIALS_FILE: '/c',
  };

  test('the launcher names the remote and the helper it trusts, both or neither', () => {
    const remote = {
      AGENT_GIT_REMOTE_URL: 'https://git.test/agent.git',
      AGENT_GIT_CREDENTIAL_HELPER: '!git-credential-agent /c',
    };
    const started = startup({ ...hosted, ...remote });
    expect(started.kind === 'configured' && started.value.gitRemote).toEqual({
      url: 'https://git.test/agent.git',
      credentialHelper: '!git-credential-agent /c',
    });
    const off = startup(hosted);
    expect(off.kind === 'configured' && off.value.gitRemote).toBeUndefined();
    expect(
      startup({ ...hosted, AGENT_GIT_REMOTE_URL: remote.AGENT_GIT_REMOTE_URL })
    ).toEqual({
      kind: 'invalid',
      message: 'AGENT_GIT_CREDENTIAL_HELPER is not set',
    });
    for (const url of ['ssh://git.test/a.git', 'https://u:p@git.test/a.git'])
      expect(
        startup({ ...hosted, ...remote, AGENT_GIT_REMOTE_URL: url })
      ).toEqual({
        kind: 'invalid',
        message:
          'AGENT_GIT_REMOTE_URL is not an http(s) URL without credentials',
      });
  });
});

describe('runFiles', () => {
  test('needs both files the launcher watches', () => {
    expect(
      runFiles({
        MUPPET_LAST_GOOD_FILE: '/s/last-good',
        MUPPET_RESTART_FILE: '/s/.restart',
      })
    ).toEqual({
      kind: 'configured',
      value: { lastGood: '/s/last-good', restart: '/s/.restart' },
    });
    expect(runFiles({ MUPPET_RESTART_FILE: '/r' })).toEqual({
      kind: 'invalid',
      message: 'MUPPET_LAST_GOOD_FILE is not set',
    });
    expect(runFiles({ MUPPET_LAST_GOOD_FILE: '/l' })).toEqual({
      kind: 'invalid',
      message: 'MUPPET_RESTART_FILE is not set',
    });
  });
});

describe('addresses', () => {
  const enrolled = {
    MACRO_API_KEY: 'mak_secret',
    MACRO_GATEWAY: 'https://dev-gateway.macro.com',
    OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL: 'https://storage.internal/dss',
    OVERRIDE_AUTH_SERVICE_URL: 'https://auth.internal',
    OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL: 'https://cognition.internal',
    OVERRIDE_AGENT_HARNESS_SERVICE_URL: 'https://harness.internal',
    OVERRIDE_SCHEDULED_ACTION_SERVICE_URL: 'https://scheduled.internal',
    OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL: 'wss://connection.internal/cg',
    OVERRIDE_MCP_SERVICE_URL: 'https://mcp.internal',
    OVERRIDE_AGENT_HARNESS_EGRESS_URL: 'https://egress.internal',
    OVERRIDE_STATIC_FILE_SERVICE_URL: 'https://static-files.internal/',
  };

  test("maps enrollment's service URLs onto the SDK's hosts, and the rest onto the gateway's routes", () => {
    expect(addresses(enrolled)).toEqual({
      kind: 'configured',
      value: {
        presence: 'wss://connection.internal/cg',
        speech: 'https://egress.internal/brain/inference',
        brain: 'https://egress.internal/brain',
        hosts: {
          storage: 'https://storage.internal/dss',
          properties: 'https://storage.internal/dss',
          search: 'https://storage.internal/dss',
          auth: 'https://auth.internal',
          cognition: 'https://cognition.internal',
          'agent-harness': 'https://harness.internal',
          'scheduled-action': 'https://scheduled.internal',
          connection: 'https://connection.internal/cg',
          email: 'https://dev-gateway.macro.com/email',
          calendar: 'https://dev-gateway.macro.com/calendar',
          notification: 'https://dev-gateway.macro.com/notification',
          contacts: 'https://dev-gateway.macro.com/contacts',
          unfurl: 'https://dev-gateway.macro.com/unfurl',
          'static-files': 'https://static-files.internal',
        },
      },
    });
  });

  test('with only the gateway, every service is on its route there, and static files, not behind it, nowhere', () => {
    const configured = addresses({
      MACRO_GATEWAY: 'https://gateway.macro.com/',
    });
    expect(
      configured.kind === 'configured' &&
        'static-files' in configured.value.hosts
    ).toBe(false);
    expect(configured).toMatchObject({
      kind: 'configured',
      value: {
        presence: 'wss://gateway.macro.com/connection-gateway',
        speech:
          'https://gateway.macro.com/agent-harness-egress/brain/inference',
        hosts: {
          storage: 'https://gateway.macro.com/dss',
          connection: 'https://gateway.macro.com/connection-gateway',
          'agent-harness': 'https://gateway.macro.com/agent-harness',
        },
      },
    });
  });

  test("a call's speech goes where enrollment says (MACRO_SPEECH_URL), not via the gateway", () => {
    expect(
      addresses({
        MACRO_GATEWAY: 'http://proxy:21233',
        MACRO_SPEECH_URL: 'http://agent-harness-service:8102/brain/inference/',
      })
    ).toMatchObject({
      kind: 'configured',
      value: { speech: 'http://agent-harness-service:8102/brain/inference' },
    });
    expect(
      addresses({
        MACRO_GATEWAY: 'https://g.example',
        MACRO_SPEECH_URL: 'not a url',
      })
    ).toMatchObject({ kind: 'invalid' });
  });

  test('the CAPTCHA brain and owner links go where enrollment says', () => {
    const configured = addresses({
      MACRO_GATEWAY: 'http://proxy:30734',
      OVERRIDE_AGENT_HARNESS_EGRESS_URL: 'http://agent-harness-service:8102/',
      OVERRIDE_APP_SERVICE_URL: 'http://localhost:3005/',
    });
    expect(configured).toMatchObject({
      kind: 'configured',
      value: {
        brain: 'http://agent-harness-service:8102/brain',
        webApp: 'http://localhost:3005',
      },
    });
  });

  test('needs the gateway, and URLs that parse, naming the key and never a value', () => {
    expect(addresses({ MACRO_API_KEY: 'mak_secret' })).toEqual({
      kind: 'invalid',
      message: 'MACRO_GATEWAY is not in the credentials',
    });
    const bad = addresses({
      ...enrolled,
      OVERRIDE_AUTH_SERVICE_URL: 'not a url',
    });
    expect(bad).toEqual({
      kind: 'invalid',
      message: 'OVERRIDE_AUTH_SERVICE_URL is not a URL',
    });
  });
});

const exited = (code: number): never => {
  throw new Error(`exited ${code}`);
};

test('a start that is not configured exports its spans, then exits with the configuration code', async () => {
  const events: string[] = [];

  await expect(
    startOrExit(
      async () => {
        throw new NotConfigured('no claude', { cause: new Error('ENOENT') });
      },
      {
        flush: async () => {
          events.push('flush');
        },
        wait: () => new Promise(() => undefined),
        report: (message) => events.push(message),
        exit: (code) => {
          events.push(`exit ${code}`);
          return exited(code);
        },
      }
    )
  ).rejects.toThrow('exited 78');

  expect(events).toEqual([
    'flush',
    "can't start: no claude",
    `exit ${exitCodes.configuration}`,
  ]);
});

test('an unreachable collector delays a failed start only by the flush limit', async () => {
  const waited: number[] = [];

  await expect(
    startOrExit(
      async () => {
        throw new NotConfigured('no key');
      },
      {
        flush: () => new Promise(() => undefined),
        wait: async (ms) => {
          waited.push(ms);
        },
        report: () => undefined,
        exit: exited,
      }
    )
  ).rejects.toThrow('exited 78');

  expect(waited).toEqual([startFlushLimitMs]);
});

test('any other failure of the start is exported too, then rethrown, not turned into an exit', async () => {
  const failure = new Error('schedules unreachable');
  let flushed = false;

  await expect(
    startOrExit(
      async () => {
        throw failure;
      },
      {
        flush: async () => {
          flushed = true;
        },
        wait: () => new Promise(() => undefined),
        report: () => undefined,
        exit: exited,
      }
    )
  ).rejects.toBe(failure);

  expect(flushed).toBe(true);
});

test('what is not configured keeps its cause', async () => {
  const cause = new Error('ENOENT');
  const error = await configured(() => {
    throw cause;
  }).catch((thrown: unknown) => thrown);

  expect(error).toBeInstanceOf(NotConfigured);
  expect(error).toMatchObject({
    name: 'NotConfigured',
    message: 'ENOENT',
    cause,
  });
});
