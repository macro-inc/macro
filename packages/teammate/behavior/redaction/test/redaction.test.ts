import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { z } from 'zod';
import { maskSecrets, maskSecretsIn, maskSecretsInJson } from '../index.ts';

// The table and the corpus are `crates/platform/auth/secret_masking`'s: the crate runs the
// same corpus, so the Rust and TypeScript maskers agree case by case.
const crate = join(
  import.meta.dir,
  '..',
  '..',
  '..',
  '..',
  '..',
  'crates',
  'platform',
  'auth',
  'secret_masking'
);

test("the shapes are the secret_masking crate's, word for word", async () => {
  const ours = await Bun.file(
    join(import.meta.dir, '..', 'shapes.json')
  ).text();
  const crates = await Bun.file(join(crate, 'shapes.json')).text();
  expect(ours).toBe(crates);
});

const fixtures = z.array(
  z
    .object({
      name: z.string(),
      text: z.array(z.string()),
      label: z.string().optional(),
      known: z
        .array(
          z
            .object({ name: z.string().optional(), value: z.array(z.string()) })
            .strict()
        )
        .optional(),
      expected: z.array(z.string()).optional(),
      count: z.number().optional(),
    })
    .strict()
);

test("every case of the crate's corpus masks as written", async () => {
  const corpus = fixtures.parse(
    await Bun.file(join(crate, 'fixtures.json')).json()
  );
  for (const fixture of corpus) {
    const text = fixture.text.join('');
    const options = {
      label: fixture.label,
      known: (fixture.known ?? []).map(({ name, value }) => ({
        name,
        value: value.join(''),
      })),
    };
    const masked = maskSecrets(text, options);
    expect([fixture.name, masked]).toEqual([
      fixture.name,
      {
        value: fixture.expected?.join('') ?? text,
        count: fixture.count ?? 0,
      },
    ]);
    // Masked again, nothing more is.
    expect([fixture.name, maskSecrets(masked.value, options)]).toEqual([
      fixture.name,
      { value: masked.value, count: 0 },
    ]);
  }
});

// Fake tokens of real shapes. Those the repository's or GitHub's secret
// scan would flag are written as joined strings.

test('known token shapes keep their prefix and lose the rest', () => {
  const cases: readonly (readonly [string, string])[] = [
    [
      `bot token ${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv here`,
      'bot token xoxb-…[redacted 44 chars] here',
    ],
    [`${'xoxp-'}1111111111-2222222222`, 'xoxp-…[redacted 21 chars]'],
    [`${'xoxa-'}2-abcdefghij`, 'xoxa-…[redacted 12 chars]'],
    [`${'xoxr-'}refresh-abcdefghij`, 'xoxr-…[redacted 18 chars]'],
    [`${'xoxe-'}1-AbCdEfGhIjKlMn`, 'xoxe-…[redacted 16 chars]'],
    [
      `app: ${'xapp-'}1-A0123456789-0123456789012-abcdef`,
      'app: xapp-…[redacted 34 chars]',
    ],
    [
      'sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWx-yz012345',
      'sk-ant-…[redacted 39 chars]',
    ],
    ['sk-proj-AbCdEfGhIjKlMnOpQrStUv01', 'sk-proj-…[redacted 24 chars]'],
    ['OPENAI=sk-AbCdEfGhIjKlMnOpQrSt0123', 'OPENAI=sk-…[redacted 24 chars]'],
    ['sk_live_AbCdEfGhIjKlMnOp0123', 'sk_live_…[redacted 20 chars]'],
    ['rk_test_AbCdEfGhIjKlMnOp0123', 'rk_test_…[redacted 20 chars]'],
    ['whsec_AbCdEfGhIjKlMnOpQrSt0123', 'whsec_…[redacted 24 chars]'],
    [
      `${'ghp_'}AbCdEfGhIjKlMnOpQrStUvWxYz0123456789`,
      'ghp_…[redacted 36 chars]',
    ],
    [
      `${'gho_'}AbCdEfGhIjKlMnOpQrStUvWxYz0123456789`,
      'gho_…[redacted 36 chars]',
    ],
    [
      `${'ghs_'}AbCdEfGhIjKlMnOpQrStUvWxYz0123456789`,
      'ghs_…[redacted 36 chars]',
    ],
    [
      `${'github_pat_'}11ABCDEFG0abcdefghij_KLMNOPQRSTUVWXYZ0123456789`,
      'github_pat_…[redacted 47 chars]',
    ],
    ['glpat-AbCdEfGhIjKlMnOpQrSt', 'glpat-…[redacted 20 chars]'],
    [`key ${'AKIA'}ABCDEFGHIJ012345.`, 'key AKIA…[redacted 16 chars].'],
    [`${'ASIA'}ABCDEFGHIJ012345`, 'ASIA…[redacted 16 chars]'],
    ['AIzaSyAbCdEfGhIjKlMnOpQrStUvWxYz0123456', 'AIza…[redacted 35 chars]'],
    ['npm_AbCdEfGhIjKlMnOpQrStUvWxYz0123456789', 'npm_…[redacted 36 chars]'],
    [
      'pypi-AgEIcHlwaS5vcmcCJDAwMDAwMDAwLTAwMDAtMDAwMC0wMDAwLTAwMDAwMDAwMDAwMA',
      'pypi-…[redacted 66 chars]',
    ],
    ['hf_AbCdEfGhIjKlMnOpQrStUvWxYz0123', 'hf_…[redacted 30 chars]'],
    [
      'Authorization: Bearer abc.DEF-ghi_jkl~mno/pqr+stu=',
      'Authorization: Bearer …[redacted 28 chars]',
    ],
    [
      `https://hooks.slack.com/${'services'}/T0ABCDEFG/B0ABCDEFG/R7tKq2LmZ8vXw3NpBj6YcHs1`,
      'https://hooks.slack.com/services/…[redacted 44 chars]',
    ],
    [
      'token eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhZ2VudCJ9.c2lnbmF0dXJlX2hlcmU',
      'token eyJ…[redacted 58 chars]',
    ],
  ];
  for (const [text, expected] of cases)
    expect(maskSecrets(text)).toEqual({ value: expected, count: 1 });
});

test('a private key block is masked to its end, or to the end of a cut text', () => {
  const begin = `-----BEGIN ${'RSA PRIVATE KEY'}-----`;
  const end = `-----END ${'RSA PRIVATE KEY'}-----`;
  expect(maskSecrets(`a\n${begin}\nMIIEow\nIBAAK\n${end}\nb`)).toEqual({
    value: `a\n${begin}…[redacted 43 chars]\nb`,
    count: 1,
  });
  expect(maskSecrets(`${begin}\nMIIEow`)).toEqual({
    value: `${begin}…[redacted 7 chars]`,
    count: 1,
  });
});

test('long random-looking strings are masked whole, with no hint', () => {
  const cases: readonly (readonly [string, string])[] = [
    [
      'Verification Token Q2xhdWRlUmVkYWN0aW9u7Tst',
      'Verification Token …[redacted 24 chars]',
    ],
    [
      'Signing Secret 8f14e45fceea167a5a36dedd4bea2543',
      'Signing Secret …[redacted 32 chars]',
    ],
    [
      'https://api.example.com/oauth?client=a1&token=R7tKq2LmZ8vXw3NpBj6YcHs1',
      'https://api.example.com/oauth?client=a1&token=…[redacted 24 chars]',
    ],
    [
      'api_key: 8f14e45fceea167a5a36dedd4bea2543',
      'api_key: …[redacted 32 chars]',
    ],
    [
      'blob aB3dE9fG+1hIj/K2lMnO4pQrS5tUvW== end',
      'blob …[redacted 32 chars] end',
    ],
  ];
  for (const [text, expected] of cases)
    expect(maskSecrets(text)).toEqual({ value: expected, count: 1 });
});

test('ids, hashes, words, paths, public keys and images stay', () => {
  const kept: readonly string[] = [
    'doc 550e8400-e29b-41d4-a716-446655440000 opened',
    'bot|0192f0c4-7a1e-7c3b-9d2e-5f6a7b8c9d0e',
    'commit 9fceb02d0ae598e95dc970b74767f19372d61af8',
    'sha256 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
    'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
    'https://macro.com/app/md/550e8400-e29b-41d4-a716-446655440000',
    '/home/agent/state/private/owner/screenshots/1764600000000.png',
    'agentSessionLogSubscription',
    'MacroAgentSessionLogAppended',
    'useFeatureFlagEnabledForTeam2024.ts',
    'iPhone15ProMaxUserAgentString',
    'handleOAuth2CallbackForGoogle',
    'FormSubmissionReceivedEventV2Handler',
    'internationalization_and_localization',
    'sk-loading-spinner-2-wide-variant',
    'xoxo-friends-of-the-fan-club',
    'see the bearer access_token_documentation_page',
    'trace 4bf92f3577b34da6a3ce929d0e0e4736',
    'https://example.com/users/507f1f77bcf86cd799439011',
    'https://docs.example.com/document/d/1BxiMVs0XRA5nFMdKvBdBZjgmUUqptlbs74OgvE2upms/edit',
    'pi_3MtwBwLkdIwHu7ix28a3tqPa',
    'risk-assessment-2026-q3-report-final',
    'pk_live_AbCdEfGhIjKlMnOp0123',
    '- textbox "Bot User OAuth Token" [ref=e12]',
    '<img src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==">',
    'short Ab3dEf9h',
  ];
  for (const text of kept)
    expect(maskSecrets(text)).toEqual({ value: text, count: 0 });
});

test('a snapshot keeps its refs and loses the token beside them', () => {
  const snapshot = [
    '- heading "OAuth Tokens" [level=2] [ref=e7]',
    '- textbox "Bot User OAuth Token" [ref=e12]: ' +
      `${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv`,
    '- button "Copy" [ref=e13]',
    '- textbox "Signing Secret" [ref=e15]: 8f14e45fceea167a5a36dedd4bea2543',
  ].join('\n');
  expect(maskSecrets(snapshot)).toEqual({
    value: [
      '- heading "OAuth Tokens" [level=2] [ref=e7]',
      '- textbox "Bot User OAuth Token" [ref=e12]: xoxb-…[redacted 44 chars]',
      '- button "Copy" [ref=e13]',
      '- textbox "Signing Secret" [ref=e15]: …[redacted 32 chars]',
    ].join('\n'),
    count: 2,
  });
});

test('masking twice masks nothing more, a private key block included', () => {
  const once = maskSecrets(
    [
      `${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv and Q2xhdWRlUmVkYWN0aW9u7Tst`,
      `-----BEGIN ${'PRIVATE KEY'}-----`,
      'MIIEow',
      `-----END ${'PRIVATE KEY'}-----`,
      '- button "Save" [ref=e5]',
    ].join('\n')
  );
  expect(once).toEqual({
    value: [
      'xoxb-…[redacted 44 chars] and …[redacted 24 chars]',
      `-----BEGIN ${'PRIVATE KEY'}-----…[redacted 33 chars]`,
      '- button "Save" [ref=e5]',
    ].join('\n'),
    count: 3,
  });
  expect(maskSecrets(once.value)).toEqual({ value: once.value, count: 0 });
});

test('a token right after an escape in JSON text is masked', () => {
  expect(
    maskSecrets(`{"title":"Tokens\\n${'xoxb-'}1234567890-abcdefghij"}`)
  ).toEqual({
    value: '{"title":"Tokens\\nxoxb-…[redacted 21 chars]"}',
    count: 1,
  });
});

test('nested values are masked through arrays and plain objects, keys kept', () => {
  expect(
    maskSecretsIn({
      kind: 'succeeded',
      output: {
        snapshot: `${'xapp-'}1-A0123456789-0123456789012-abcdef`,
        count: 3,
        list: ['plain', 'sk-proj-AbCdEfGhIjKlMnOpQrStUv01'],
      },
      logs: '',
    })
  ).toEqual({
    value: {
      kind: 'succeeded',
      output: {
        snapshot: 'xapp-…[redacted 34 chars]',
        count: 3,
        list: ['plain', 'sk-proj-…[redacted 24 chars]'],
      },
      logs: '',
    },
    count: 2,
  });
});

test("a media block's bytes stay whole, and the text beside them is masked", () => {
  const png =
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  expect(
    maskSecretsIn([
      {
        type: 'image',
        source: { type: 'base64', media_type: 'image/png', data: png },
      },
      { type: 'text', text: `${'xoxb-'}1234567890-abcdefghij` },
      { file: { base64: png, note: `${'xoxb-'}1234567890-abcdefghij` } },
    ])
  ).toEqual({
    value: [
      {
        type: 'image',
        source: { type: 'base64', media_type: 'image/png', data: png },
      },
      { type: 'text', text: 'xoxb-…[redacted 21 chars]' },
      { file: { base64: png, note: 'xoxb-…[redacted 21 chars]' } },
    ],
    count: 2,
  });
});

test('objects other than plain ones are masked as their JSON', () => {
  expect(
    maskSecretsInJson({
      at: new URL(
        'https://api.example.com/hook?token=R7tKq2LmZ8vXw3NpBj6YcHs1'
      ),
    })
  ).toEqual({
    value: { at: 'https://api.example.com/hook?token=…[redacted 24 chars]' },
    count: 1,
  });
});

test('each masked piece of a slash-separated run counts', () => {
  expect(
    maskSecrets('R7tKq2LmZ8vXw3NpBj6YcHs1/Q2xhdWRlUmVkYWN0aW9u7Tst')
  ).toEqual({
    value: '…[redacted 24 chars]/…[redacted 24 chars]',
    count: 2,
  });
});

test("an object's key labels the hex under it as a secret, or not", () => {
  expect(
    maskSecretsIn({
      api_key: '8f14e45fceea167a5a36dedd4bea2543',
      commit: '8f14e45fceea167a5a36dedd4bea2543',
    })
  ).toEqual({
    value: {
      api_key: '…[redacted 32 chars]',
      commit: '8f14e45fceea167a5a36dedd4bea2543',
    },
    count: 1,
  });
});

test('text nested under a media block is still masked; only its bytes are kept', () => {
  expect(
    maskSecretsIn({
      type: 'document',
      meta: { type: 'text', data: `${'xoxb-'}1234567890-abcdefghij` },
    })
  ).toEqual({
    value: {
      type: 'document',
      meta: { type: 'text', data: 'xoxb-…[redacted 21 chars]' },
    },
    count: 1,
  });
});

test('long texts made to be slow are scanned in linear time', () => {
  const texts: readonly string[] = [
    `${'a-'.repeat(200_000)}${'Ab3'.repeat(100_000)}`,
    'sk- sk_live_ Bearer eyJ. '.repeat(20_000),
    `-----BEGIN ${'PRIVATE KEY'}-----\n`.repeat(20_000),
    // No URL, but every letter could start a scheme.
    'a.'.repeat(200_000),
    `x${'Xsk-ant-'.repeat(50_000)}`,
    'a://b:'.repeat(50_000),
    // Every shape's `holds` check fails, over and over.
    'password='.repeat(10_000),
    'cookie:'.repeat(10_000),
    'bearer abcdefghijklmnopqrstuv '.repeat(20_000),
  ];
  for (const text of texts) {
    const started = performance.now();
    maskSecrets(text);
    expect(performance.now() - started).toBeLessThan(2_000);
  }
});
