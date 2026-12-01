import { expect, test } from 'bun:test';
import { showImage, toolContent } from '../content.ts';

const png = showImage('image/png', new Uint8Array([1, 2, 3]));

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
    { type: 'image', data: 'AQID', mimeType: 'image/png' },
  ]);
});

test('images anywhere in the output are numbered in order', () => {
  const jpeg = showImage('image/jpeg', new Uint8Array([4]));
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
    { count: 2, base64Chars: 1_000 }
  );
  expect(images).toHaveLength(2);
  expect(text?.type === 'text' && text.text).toContain(
    'not shown: a result shows at most 2 images'
  );
  const [big, ...none] = toolContent(
    { kind: 'succeeded', output: png, logs: '' },
    { count: 4, base64Chars: 3 }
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
