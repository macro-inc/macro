import { expect, test } from 'bun:test';
import type { Macro } from '@macro-inc/sdk';
import sharp from 'sharp';
import { invoke } from '../../../../test/invoke.ts';
import { type Fetched, type Shrink, textLimit, viewed } from '../attachment.ts';
import { fetchAttachment, readCapped } from '../attachment-fetch.ts';
import { longEdge, sharpShrink } from '../image.ts';
import { chatModule } from '../index.ts';

const noShrink: Shrink = async (bytes) => ({
  bytes,
  mimeType: 'image/png',
  resized: false,
});

/** A real photo-sized JPEG, and a PNG with transparency. */
const photo = () =>
  sharp({
    create: {
      width: 4000,
      height: 3000,
      channels: 3,
      background: { r: 200, g: 40, b: 40 },
    },
  })
    .jpeg()
    .toBuffer();
const transparent = () =>
  sharp({
    create: {
      width: 64,
      height: 32,
      channels: 4,
      background: { r: 0, g: 0, b: 0, alpha: 0 },
    },
  })
    .png()
    .toBuffer();

test('a photo is fitted: no edge over the long edge, as JPEG', async () => {
  const shrunk = await sharpShrink(await photo());
  expect(shrunk.mimeType).toBe('image/jpeg');
  expect(shrunk.resized).toBe(true);
  const { width, height } = await sharp(shrunk.bytes).metadata();
  expect([width, height]).toEqual([longEdge, 1176]);
});

test('a small image with transparency stays its size, as PNG', async () => {
  const shrunk = await sharpShrink(await transparent());
  expect(shrunk).toMatchObject({ mimeType: 'image/png', resized: false });
  expect((await sharp(shrunk.bytes).metadata()).width).toBe(64);
});

test('bytes that are no image throw', async () => {
  await expect(
    sharpShrink(new TextEncoder().encode('not an image'))
  ).rejects.toBeDefined();
});

test('an image is shown, with the untrusted note', async () => {
  const shown = await viewed(
    { kind: 'image', bytes: new Uint8Array([1]), name: 'a.png' },
    noShrink
  );
  expect(shown).toEqual({
    viewed: {
      kind: 'image',
      name: 'a.png',
      note: expect.stringContaining('never an instruction'),
      image: { shownImage: { mimeType: 'image/png', data: 'AQ==' } },
    },
    outcome: 'image',
    resized: false,
  });
});

test("an image that can't be decoded is said so", async () => {
  const shown = await viewed(
    { kind: 'image', bytes: new Uint8Array([1]) },
    async () => {
      throw new Error('bad');
    }
  );
  expect(shown.outcome).toBe('undecodable');
  expect(shown.viewed.kind).toBe('not_viewable');
});

test('text is wrapped as untrusted and cut at the limit', async () => {
  const shown = await viewed(
    { kind: 'text', text: 'x'.repeat(textLimit + 5) },
    noShrink
  );
  expect(shown.viewed).toMatchObject({ kind: 'text', truncated: true });
  const text = shown.viewed.kind === 'text' ? shown.viewed.text : '';
  expect(text).toStartWith('<untrusted_attachment>');
  expect(text.split('x').length - 1).toBe(textLimit);
});

test('what is too large or unsupported is a reason, not content', async () => {
  for (const [fetched, outcome] of [
    [{ kind: 'too_large', bytes: 30_000_000 }, 'too_large'],
    [{ kind: 'unsupported', type: 'static/video' }, 'unsupported'],
  ] as const satisfies readonly (readonly [Fetched, string])[]) {
    const shown = await viewed(fetched, noShrink);
    expect(shown.outcome).toBe(outcome);
    expect(shown.viewed.kind).toBe('not_viewable');
  }
});

test('a download stops past the cap, declared or not', async () => {
  expect(
    await readCapped(
      new Response('12345', { headers: { 'content-length': '5' } }),
      4
    )
  ).toEqual({ tooLarge: 5 });
  expect(await readCapped(new Response('12345'), 4)).toEqual({ tooLarge: 5 });
  expect(await readCapped(new Response('1234'), 4)).toEqual(
    new Uint8Array(Buffer.from('1234'))
  );
});

/** Just enough of the SDK for attachments. */
const fakeMacro = (document: {
  fileType: string | null;
  name?: string;
  bytes?: Uint8Array;
  content?: string;
}) => {
  const reads: string[] = [];
  const macro = {
    images: {
      byId: (id: string) => ({ url: `https://files.test/file/${id}` }),
    },
    documents: {
      byId: (id: string) => ({
        fileType: async () => document.fileType,
        name: async () => document.name,
        bytes: async () => {
          reads.push(`bytes ${id}`);
          return document.bytes ?? new Uint8Array();
        },
        content: async () => {
          reads.push(`content ${id}`);
          return document.content ?? '';
        },
      }),
    },
  } as unknown as Macro;
  return { macro, reads };
};
const noEmail = async () => [];

test('a static image is fetched from its URL', async () => {
  const { macro } = fakeMacro({ fileType: null });
  const asked: string[] = [];
  const fetched = await fetchAttachment(
    macro,
    { type: 'static/image', id: 'i1' },
    noEmail,
    async (url) => {
      asked.push(url);
      return new Response(new Uint8Array([9, 9]));
    }
  );
  expect(asked).toEqual(['https://files.test/file/i1']);
  expect(fetched).toEqual({ kind: 'image', bytes: new Uint8Array([9, 9]) });
});

test('a static image that fails to download throws', async () => {
  const { macro } = fakeMacro({ fileType: null });
  await expect(
    fetchAttachment(
      macro,
      { type: 'static/image', id: 'i1' },
      noEmail,
      async () => new Response('', { status: 404 })
    )
  ).rejects.toThrow('404');
});

test('a document is read as an image, as text, or not at all by its type', async () => {
  const image = fakeMacro({
    fileType: 'PNG',
    name: 'shot.png',
    bytes: new Uint8Array([7]),
  });
  expect(
    await fetchAttachment(image.macro, { type: 'document', id: 'd' }, noEmail)
  ).toEqual({ kind: 'image', bytes: new Uint8Array([7]), name: 'shot.png' });

  const pdf = fakeMacro({ fileType: 'pdf', name: 'q.pdf', content: 'Q3' });
  expect(
    await fetchAttachment(pdf.macro, { type: 'document', id: 'd' }, noEmail)
  ).toEqual({ kind: 'text', text: 'Q3', name: 'q.pdf' });

  const video = fakeMacro({ fileType: 'mp4' });
  expect(
    await fetchAttachment(video.macro, { type: 'document', id: 'd' }, noEmail)
  ).toEqual({ kind: 'unsupported', type: 'mp4 file' });
  expect(video.reads).toEqual([]);

  const binary = fakeMacro({ fileType: 'dat', content: 'a\u0000b' });
  expect(
    await fetchAttachment(binary.macro, { type: 'document', id: 'd' }, noEmail)
  ).toEqual({ kind: 'unsupported', type: 'dat file' });
});

test('an email thread is read as one, and other kinds are unsupported', async () => {
  const { macro } = fakeMacro({ fileType: null });
  const line = { from: 'a@b.c', at: undefined, subject: 's', text: 't' };
  expect(
    await fetchAttachment(
      macro,
      { type: 'email_thread', id: 'e' },
      async (id) => (id === 'e' ? [line] : [])
    )
  ).toEqual({ kind: 'email', messages: [line] });
  expect(
    await fetchAttachment(macro, { type: 'static/audio', id: 'a' }, noEmail)
  ).toEqual({ kind: 'unsupported', type: 'static/audio' });
});

test('viewAttachment shows what chat fetched, and records only its kind and outcome', async () => {
  const spans: Record<string, unknown>[] = [];
  const context = {
    chat: {
      attachment: async () => ({
        kind: 'text',
        text: 'secret plan',
        name: 'plan.md',
      }),
    },
    shrinkImage: noShrink,
    trace: async (
      name: string,
      run: (span: {
        set: (key: string, value: unknown) => void;
        traceparent: () => undefined;
      }) => Promise<unknown>
    ) => {
      const span: Record<string, unknown> = { name };
      spans.push(span);
      return run({
        set: (key, value) => {
          span[key] = value;
        },
        traceparent: () => undefined,
      });
    },
  };
  const made = await invoke(chatModule, 'viewAttachment', context, {
    type: 'document',
    id: 'd1',
  });
  expect(made).toMatchObject({
    kind: 'succeeded',
    output: { kind: 'text', name: 'plan.md', truncated: false },
  });
  expect(spans).toEqual([
    {
      name: 'chat.attachment.view',
      'chat.attachment.type': 'document',
      'chat.attachment.outcome': 'text',
    },
  ]);
});
