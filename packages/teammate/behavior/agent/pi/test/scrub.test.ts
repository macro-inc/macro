import { expect, test } from 'bun:test';
import { createHash } from 'node:crypto';
import { type Hashed, scrub } from '../scrub.ts';

const hash = (content: Hashed): string =>
  createHash('sha256')
    .update(
      'base64' in content
        ? Buffer.from(content.base64, 'base64')
        : Buffer.from(content.text)
    )
    .digest('hex');

const secrets = [
  { name: 'MACRO_API_KEY', value: 'macro-key-0123456789abcdef' },
  { name: 'relay', value: 'relay-capability-token-xyz' },
  { name: 'PIN', value: '1234' },
];

test('a secret this teammate holds is replaced by its name wherever it appears', () => {
  const scrubbed = scrub(
    {
      type: 'message',
      message: {
        role: 'toolResult',
        content: [
          {
            type: 'text',
            text: '{"output":"key=macro-key-0123456789abcdef and relay-capability-token-xyz"}',
          },
        ],
      },
    },
    { secrets, hash }
  );
  expect(scrubbed.entry).toEqual({
    type: 'message',
    message: {
      role: 'toolResult',
      content: [
        {
          type: 'text',
          text: '{"output":"key=…[redacted MACRO_API_KEY] and …[redacted relay]"}',
        },
      ],
    },
  });
  expect(scrubbed.redactions).toBe(2);
});

// Which shapes are masked, and how, is `crates/platform/auth/secret_masking`'s corpus,
// run by `redaction/test/redaction.test.ts`.

test('an image leaves the transcript as a blob, named by its hash', () => {
  const data = Buffer.from('not really a png').toString('base64');
  const scrubbed = scrub(
    {
      type: 'message',
      message: {
        role: 'toolResult',
        content: [{ type: 'image', data, mimeType: 'image/png' }],
      },
    },
    { secrets: [], hash }
  );
  const sha256 = hash({ base64: data });
  expect(scrubbed.blobs).toEqual([
    { sha256, mimeType: 'image/png', base64: data },
  ]);
  expect(scrubbed.entry).toEqual({
    type: 'message',
    message: {
      role: 'toolResult',
      content: [
        { type: 'text', text: `[image sha256:${sha256} image/png 16 bytes]` },
      ],
    },
  });
});

test('a text block over 64 KB keeps its first and last 8 KB', () => {
  const text = `${'a'.repeat(40_000)}${'b'.repeat(40_000)}`;
  const scrubbed = scrub({ type: 'text', text }, { secrets: [], hash });
  expect(scrubbed.entry).toEqual({
    type: 'text',
    text: `${'a'.repeat(8192)}[… ${80_000 - 16_384} characters, sha256:${hash({ text })}]${'b'.repeat(8192)}`,
  });
});

test("an entry's ids and structure come through unchanged", () => {
  const entry = {
    type: 'custom',
    customType: 'macro.wake',
    id: 'a1b2c3d4',
    parentId: null,
    data: { wakeId: '0190e3b0-0000-7000-8000-0000000000c1', run: 1 },
  };
  expect(scrub(entry, { secrets, hash })).toEqual({
    entry,
    blobs: [],
    redactions: 0,
  });
});
