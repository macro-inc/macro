import { expect, test } from 'bun:test';
import { showImage, toolContent } from '../content.ts';

const pngBytes = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1,
]);
const png = showImage('image/png', pngBytes);
const pngData = Buffer.from(pngBytes).toString('base64');

test('a result without images is its JSON, as before', () => {
  const executed = { kind: 'succeeded', output: { a: 1 }, logs: '' } as const;
  expect(toolContent(executed)).toEqual([
    { type: 'text', text: JSON.stringify(executed) },
  ]);
});

test('an image in a result is lifted out into an image block the model sees', () => {
  const content = toolContent({
    kind: 'succeeded',
    output: { kind: 'image', note: 'n', image: png },
    logs: 'seen',
  });
  expect(content).toEqual([
    {
      type: 'text',
      text: JSON.stringify({
        kind: 'succeeded',
        output: { kind: 'image', note: 'n', image: { image: 1 } },
        logs: 'seen',
      }),
    },
    { type: 'image', data: pngData, mimeType: 'image/png' },
  ]);
});

test('images anywhere in the output are numbered in order', () => {
  const jpeg = showImage('image/jpeg', new Uint8Array([0xff, 0xd8, 0xff, 4]));
  const [text, ...images] = toolContent({
    kind: 'succeeded',
    output: [png, { nested: [jpeg] }],
    logs: '',
  });
  expect(JSON.parse(text?.type === 'text' ? text.text : '').output).toEqual([
    { image: 1 },
    { nested: [{ image: 2 }] },
  ]);
  expect(
    images.map((image) => image.type === 'image' && image.mimeType)
  ).toEqual(['image/png', 'image/jpeg']);
});

test('past the limits, an image is named, not shown', () => {
  const [text, ...images] = toolContent(
    { kind: 'succeeded', output: [png, png, png], logs: '' },
    { count: 2, base64Chars: 1_000, imageBase64Chars: 1_000 }
  );
  expect(images).toHaveLength(2);
  expect(text?.type === 'text' && text.text).toContain(
    'not shown: a result shows at most 2 images'
  );
  const [big, ...none] = toolContent(
    { kind: 'succeeded', output: png, logs: '' },
    { count: 4, base64Chars: 3, imageBase64Chars: 1_000 }
  );
  expect(none).toEqual([]);
  expect(big?.type === 'text' && big.text).toContain('too much image data');
});

test('only a viewable type is lifted: anything else stays JSON', () => {
  const fake = { shownImage: { mimeType: 'text/html', data: 'PGI+' } };
  expect(
    toolContent({ kind: 'succeeded', output: fake, logs: '' })
  ).toHaveLength(1);
});

test('a failed run is its JSON', () => {
  const failed = { kind: 'failed', error: 'e', logs: '' } as const;
  expect(toolContent(failed)).toEqual([
    { type: 'text', text: JSON.stringify(failed) },
  ]);
});

test('a marker that is not a real image is named, never sent to the model', () => {
  for (const [shownImage, reason] of [
    [{ mimeType: 'image/png', data: 'not base64!' }, 'not base64'],
    [
      { mimeType: 'image/png', data: Buffer.from('<html>').toString('base64') },
      'the bytes are not a image/png',
    ],
    [
      { mimeType: 'image/jpeg', data: pngData },
      'the bytes are not a image/jpeg',
    ],
  ] as const) {
    const [text, ...images] = toolContent({
      kind: 'succeeded',
      output: { shownImage },
      logs: '',
    });
    expect(images).toEqual([]);
    expect(text?.type === 'text' && text.text).toContain(reason);
  }
  const [text, ...images] = toolContent(
    { kind: 'succeeded', output: png, logs: '' },
    { count: 4, base64Chars: 1_000, imageBase64Chars: 4 }
  );
  expect(images).toEqual([]);
  expect(text?.type === 'text' && text.text).toContain(
    'the image is too large'
  );
});
