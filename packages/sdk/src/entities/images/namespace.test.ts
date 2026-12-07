import { describe, expect, test } from 'bun:test';
import type { GenerateImageRequest } from '../../../generated/cognition/types.gen';
import type { PutFileRequest } from '../../../generated/static-files/types.gen';
import type { EntityMessageCreateData } from '../../../generated/storage/types.gen';
import { MacroClient } from '../../utils/client';
import { Channel } from '../channels/channel';
import { Document } from '../documents/document';
import { StaticImage } from './image';
import { ImagesNamespace } from './namespace';

const STATIC_FILES = 'https://static.example';

describe('images.generate', () => {
  test('sends references as typed handles and returns a sized image', async () => {
    const requests: GenerateImageRequest[] = [];
    const client = {
      hosts: { 'static-files': STATIC_FILES },
      cognition: {
        generateImage: async ({ body }: { body: GenerateImageRequest }) => {
          requests.push(body);
          return {
            data: {
              staticFileId: 'generated',
              url: `${STATIC_FILES}/file/generated`,
              mimeType: 'image/png',
              sizeBytes: 2048,
              width: 1024,
              height: 576,
            },
          };
        },
      },
    } as unknown as MacroClient;

    const image = await new ImagesNamespace(client).generate({
      prompt: 'a lighthouse at dusk',
      aspectRatio: 'widescreen',
      referenceImages: [
        Document.byId(client, 'document'),
        StaticImage.byId(client, 'upload'),
      ],
    });

    expect(requests).toEqual([
      {
        prompt: 'a lighthouse at dusk',
        aspectRatio: 'widescreen',
        referenceImages: [
          { type: 'document', id: 'document' },
          { type: 'staticFile', id: 'upload' },
        ],
      },
    ]);
    expect(image.toJSON()).toEqual({
      id: 'generated',
      url: `${STATIC_FILES}/file/generated`,
      width: 1024,
      height: 576,
      markdown: `<m-image>{"url":"${STATIC_FILES}/file/generated","alt":"","srcType":"sfs","id":"generated","width":1024,"height":576,"scale":1,"constrainedWidth":400,"constrainedHeight":400}</m-image>`,
      mimeType: 'image/png',
      sizeBytes: 2048,
      note: undefined,
    });
  });
});

describe('images.download', () => {
  test('reads an image as the caller, so a proxy that needs their key passes it', async () => {
    const seen: (string | null)[] = [];
    const server = Bun.serve({
      port: 0,
      hostname: '127.0.0.1',
      fetch: (request) => {
        const key = request.headers.get('x-macro-user-api-key');
        seen.push(key);
        return key === 'mak_test'
          ? new Response(new Uint8Array([137, 80, 78, 71]))
          : new Response('the relay needs its capability', { status: 401 });
      },
    });
    try {
      const client = new MacroClient({
        auth: { type: 'user', apiKey: 'mak_test' },
        hosts: { 'static-files': `http://127.0.0.1:${server.port}` },
      });
      const images = new ImagesNamespace(client);
      const response = await images.download(images.byId('shot'));

      expect(response.status).toBe(200);
      expect([...new Uint8Array(await response.arrayBuffer())]).toEqual([
        137, 80, 78, 71,
      ]);
      expect(seen).toEqual(['mak_test']);
    } finally {
      server.stop(true);
    }
  });
});

describe('images.upload', () => {
  test('signs the exact size, puts the bytes, and returns a sized image', async () => {
    const requests: PutFileRequest[] = [];
    const client = {
      hosts: { 'static-files': STATIC_FILES },
      staticFiles: {
        putPresignedUrl: async ({ body }: { body: PutFileRequest }) => {
          requests.push(body);
          return {
            data: {
              id: 'shot',
              file_location: `${STATIC_FILES}/file/shot`,
              upload_url: 'https://bucket.example/shot?signed',
            },
          };
        },
      },
    } as unknown as MacroClient;
    const puts: { url: string; type: string | null; size: number }[] = [];
    const realFetch = globalThis.fetch;
    globalThis.fetch = (async (url: string, init: RequestInit) => {
      puts.push({
        url,
        type: new Headers(init.headers).get('Content-Type'),
        size: new Blob([init.body as Uint8Array<ArrayBuffer>]).size,
      });
      return new Response(null, { status: 200 });
    }) as typeof fetch;
    try {
      const image = await new ImagesNamespace(client).upload(
        new Uint8Array([1, 2, 3, 4]),
        {
          fileName: 'shot.png',
          contentType: 'image/png',
          width: 640,
          height: 480,
        },
      );

      expect(requests).toEqual([
        {
          file_name: 'shot.png',
          content_type: 'image/png',
          content_length: 4,
        },
      ]);
      expect(puts).toEqual([
        {
          url: 'https://bucket.example/shot?signed',
          type: 'image/png',
          size: 4,
        },
      ]);
      expect(image.toJSON()).toMatchObject({
        id: 'shot',
        url: `${STATIC_FILES}/file/shot`,
        width: 640,
        height: 480,
      });
    } finally {
      globalThis.fetch = realFetch;
    }
  });
});

describe('channel.send with images', () => {
  test('attaches each image as a sized static image', async () => {
    const bodies: EntityMessageCreateData['body'][] = [];
    const client = {
      authConfig: { type: 'user' },
      hosts: { 'static-files': STATIC_FILES },
      storage: {
        entityMessageCreate: async ({
          body,
        }: {
          body: EntityMessageCreateData['body'];
        }) => {
          bodies.push(body);
          return { data: { id: 'message' } };
        },
      },
    } as unknown as MacroClient;

    await Channel.byId(client, 'channel').send('look', {
      images: [
        StaticImage.byId(client, 'sized', { width: 640, height: 480 }),
        StaticImage.byId(client, 'unsized'),
      ],
    });

    expect(bodies.map((body) => body.attachments)).toEqual([
      [
        {
          entity_type: 'static/image',
          entity_id: 'sized',
          width: 640,
          height: 480,
        },
        {
          entity_type: 'static/image',
          entity_id: 'unsized',
          width: null,
          height: null,
        },
      ],
    ]);
  });
});

describe('StaticImage.toMarkdown', () => {
  test('takes its alt text as a string or as { alt }', () => {
    const client = new MacroClient({
      auth: { type: 'user', apiKey: 'mak_test' },
      hosts: { 'static-files': STATIC_FILES },
    });
    const image = StaticImage.byId(client, 'shot', {
      width: 1920,
      height: 1080,
    });
    expect(image.toMarkdown({ alt: 'Full-screen screenshot' })).toBe(
      image.toMarkdown('Full-screen screenshot'),
    );
    expect(image.toMarkdown('Full-screen screenshot')).toContain(
      'Full-screen screenshot',
    );
  });
});
