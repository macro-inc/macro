import { describe, expect, test } from 'bun:test';
import { addresses } from '../addresses.ts';
import {
  configured,
  exitCodes,
  NotConfigured,
  runFiles,
  startFlushLimitMs,
  startOrExit,
  startup,
} from '../startup.ts';

const reserved = ['agent'];
/** The stdio catalog every process that holds the credentials is given. */
const catalog = { MUPPET_MCP_STDIO_CATALOG_JSON: '{}' };

describe('startup', () => {
  test('a hosted agent reads its credentials from the file it is given', () => {
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/home/macro/agent/workspace',
          MUPPET_CREDENTIALS_FILE:
            '/run/credentials/macro-agent.service/agent.env',
          ...catalog,
        },
        reserved
      )
    ).toEqual({
      kind: 'configured',
      value: {
        workspace: '/home/macro/agent/workspace',
        credentials: {
          kind: 'file',
          file: '/run/credentials/macro-agent.service/agent.env',
        },
        mcpServers: {},
        stdioCatalog: {},
        sandbox: [],
        browserEndpoint: 'http://127.0.0.1:9223',
      },
    });
  });

  test("drives the browser the image names, or the computer's default", () => {
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_CREDENTIALS_FILE: '/c',
          ...catalog,
          MUPPET_BROWSER_CDP_URL: 'http://127.0.0.1:9333',
        },
        reserved
      )
    ).toMatchObject({
      kind: 'configured',
      value: { browserEndpoint: 'http://127.0.0.1:9333' },
    });
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_CREDENTIALS_FILE: '/c',
          ...catalog,
          MUPPET_BROWSER_CDP_URL: '9333',
        },
        reserved
      )
    ).toEqual({
      kind: 'invalid',
      message: 'MUPPET_BROWSER_CDP_URL is not an http(s) URL',
    });
  });

  test('a self-hosted agent keeps SOPS when it asks for it', () => {
    expect(
      startup(
        { AGENT_WORKSPACE: '/w', MUPPET_CREDENTIALS: 'sops', ...catalog },
        reserved
      )
    ).toMatchObject({
      kind: 'configured',
      value: { credentials: { kind: 'sops' } },
    });
  });

  test("a script's process reaches Macro through the agent's relay, with names and no values", () => {
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_RELAY_URL: 'http://127.0.0.1:4000',
          MUPPET_RELAY_TOKEN: 'capability',
          MUPPET_CREDENTIAL_NAMES: 'MACRO_API_KEY,OTHER',
        },
        reserved
      )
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
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_RELAY_URL: 'http://127.0.0.1:4000',
          MUPPET_RELAY_TOKEN: 'capability',
          MUPPET_WEB_APP_URL: 'http://localhost:3005',
        },
        reserved
      )
    ).toMatchObject({
      kind: 'configured',
      value: {
        credentials: { kind: 'relayed', webApp: 'http://localhost:3005' },
      },
    });
  });

  test('names the variable that is missing', () => {
    expect(startup({ MUPPET_CREDENTIALS_FILE: '/f' }, reserved)).toEqual({
      kind: 'invalid',
      message: 'AGENT_WORKSPACE is not set',
    });
    expect(startup({ AGENT_WORKSPACE: '/w' }, reserved)).toEqual({
      kind: 'invalid',
      message: 'MUPPET_CREDENTIALS_FILE is not set',
    });
    expect(
      startup({ AGENT_WORKSPACE: '/w', MUPPET_CREDENTIALS: 'vault' }, reserved)
    ).toMatchObject({
      kind: 'invalid',
      message: expect.stringContaining('MUPPET_CREDENTIALS'),
    });
    expect(
      startup(
        { AGENT_WORKSPACE: '/w', MUPPET_RELAY_URL: 'http://127.0.0.1:1' },
        reserved
      )
    ).toEqual({ kind: 'invalid', message: 'MUPPET_RELAY_TOKEN is not set' });
  });

  test('adds the stdio MCP servers it is given', () => {
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_CREDENTIALS_FILE: '/f',
          ...catalog,
          MUPPET_MCP_SERVERS_JSON: JSON.stringify({
            computer: {
              command: '/bin/computer-use-linux',
              args: ['--display', ':1'],
              env: { DISPLAY: ':1' },
            },
            bare: { command: 'bare-mcp' },
          }),
        },
        reserved
      )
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

  test('refuses MCP servers that are not JSON, the wrong shape, or shadow its own', () => {
    for (const json of [
      '{not json',
      JSON.stringify({ x: { args: [] } }),
      JSON.stringify({ agent: { command: 'impostor' } }),
    ]) {
      const configured = startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_CREDENTIALS_FILE: '/f',
          ...catalog,
          MUPPET_MCP_SERVERS_JSON: json,
        },
        reserved
      );
      expect(configured).toMatchObject({
        kind: 'invalid',
        message: expect.stringContaining('MUPPET_MCP_SERVERS_JSON'),
      });
    }
  });
});

describe('stdio catalog', () => {
  const holding = { AGENT_WORKSPACE: '/w', MUPPET_CREDENTIALS_FILE: '/f' };

  test('is required where the credentials are held, and may be empty', () => {
    expect(startup(holding, reserved)).toEqual({
      kind: 'invalid',
      message: 'MUPPET_MCP_STDIO_CATALOG_JSON is not set',
    });
    expect(startup({ ...holding, ...catalog }, reserved)).toMatchObject({
      kind: 'configured',
      value: { stdioCatalog: {} },
    });
  });

  test('gives each allowed server its command and description', () => {
    const sqlite = {
      command: '/bin/mcp-sqlite',
      args: ['--db', '/data.db'],
      env: { LOG: '0' },
      description: 'Query a local database.',
    };
    expect(
      startup(
        {
          ...holding,
          MUPPET_MCP_STDIO_CATALOG_JSON: JSON.stringify({ sqlite }),
        },
        reserved
      )
    ).toMatchObject({
      kind: 'configured',
      value: { stdioCatalog: { sqlite } },
    });
  });

  test("a script's process hosts none, so it needs none", () => {
    expect(
      startup(
        {
          AGENT_WORKSPACE: '/w',
          MUPPET_RELAY_URL: 'http://127.0.0.1:4000',
          MUPPET_RELAY_TOKEN: 'capability',
        },
        reserved
      )
    ).toMatchObject({ kind: 'configured', value: { stdioCatalog: {} } });
  });

  test('refuses a catalog that is not JSON, the wrong shape, a bad name, or a name already taken', () => {
    for (const [json, says] of [
      ['{not json', 'not JSON'],
      [JSON.stringify({ sqlite: { command: 'x' } }), 'description'],
      [
        JSON.stringify({ 'Has Space': { command: 'x', description: '' } }),
        'Has Space',
      ],
      [
        JSON.stringify({ ['a'.repeat(41)]: { command: 'x', description: '' } }),
        '1 to 40',
      ],
      [JSON.stringify({ agent: { command: 'x', description: '' } }), 'agent'],
      [
        JSON.stringify({ computer: { command: 'x', description: '' } }),
        'computer',
      ],
    ] as const) {
      expect(
        startup(
          {
            ...holding,
            MUPPET_MCP_SERVERS_JSON: JSON.stringify({
              computer: { command: '/bin/computer-use-linux' },
            }),
            MUPPET_MCP_STDIO_CATALOG_JSON: json,
          },
          reserved
        )
      ).toMatchObject({
        kind: 'invalid',
        message: expect.stringMatching(
          new RegExp(`^MUPPET_MCP_STDIO_CATALOG_JSON .*${says}`, 's')
        ),
      });
    }
  });
});

describe('sandbox', () => {
  const hosted = {
    AGENT_WORKSPACE: '/w',
    MUPPET_CREDENTIALS_FILE: '/run/credentials/macro-agent.service/agent.env',
    CREDENTIALS_DIRECTORY: '/run/credentials/macro-agent.service',
    ...catalog,
  };

  test("under systemd credentials, children run in bubblewrap with the credentials hidden and harnessd's state read-only", () => {
    const started = startup(
      { ...hosted, HARNESSD_STATE_DIRECTORY: '/home/.system/harnessd/claude' },
      reserved
    );
    expect(started.kind === 'configured' && started.value.sandbox).toEqual([
      'bwrap',
      '--dev-bind',
      '/',
      '/',
      '--tmpfs',
      '/run/credentials/macro-agent.service',
      '--ro-bind',
      '/home/.system/harnessd/claude',
      '/home/.system/harnessd/claude',
      '--',
    ]);
  });

  test("on a computer, harnessd's state directory must be named, or the agent doesn't start", () => {
    expect(startup(hosted, reserved)).toEqual({
      kind: 'invalid',
      message: 'HARNESSD_STATE_DIRECTORY is not set',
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
        },
      },
    });
  });

  test('with only the gateway, every service is on its route there', () => {
    expect(
      addresses({ MACRO_GATEWAY: 'https://gateway.macro.com/' })
    ).toMatchObject({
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
