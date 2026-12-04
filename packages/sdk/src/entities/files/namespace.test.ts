import { describe, expect, test } from 'bun:test';
import type { PutFileRequest } from '../../../generated/static-files/types.gen';
import { MacroError } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { FilesNamespace } from './namespace';

const STATIC_FILES = 'https://static.example';
const ID = '01a1f608-6a53-744d-8262-63f8db7fe02d';

function client(staticFiles: object = {}): MacroClient {
  return {
    hosts: { 'static-files': STATIC_FILES },
    staticFiles,
  } as unknown as MacroClient;
}

describe('files.byUrl', () => {
  test('names the file a static file link points at, whatever its host', () => {
    const files = new FilesNamespace(client());

    const file = files.byUrl(
      ` https://static-file-service.macro.com/file/${ID} `,
    );

    expect(file.toJSON()).toEqual({
      id: ID,
      url: `${STATIC_FILES}/file/${ID}`,
    });
  });

  test('refuses a link that is not a static file', () => {
    const files = new FilesNamespace(client());

    expect(() => files.byUrl('https://example.com/report.pdf')).toThrow(
      MacroError,
    );
    expect(() => files.byUrl('not a url')).toThrow(MacroError);
  });
});

describe('StaticFile.bytes', () => {
  test('reads the file through the static file route as an array buffer', async () => {
    const requests: unknown[] = [];
    const files = new FilesNamespace(
      client({
        getFileDocumentation: async (options: unknown) => {
          requests.push(options);
          return { data: new TextEncoder().encode('a,b\n1,2\n').buffer };
        },
      }),
    );

    const file = files.byId(ID);

    expect(await file.text()).toBe('a,b\n1,2\n');
    expect(Array.from(await file.bytes()).slice(0, 3)).toEqual([97, 44, 98]);
    expect(requests[0]).toEqual({
      path: { file_id: ID },
      parseAs: 'arrayBuffer',
    });
  });

  test('turns a missing file into an error', async () => {
    const files = new FilesNamespace(
      client({
        getFileDocumentation: async () => ({
          error: 'Not Found',
          response: new Response(null, { status: 404 }),
        }),
      }),
    );

    await expect(files.byId(ID).bytes()).rejects.toThrow();
  });
});

describe('files.createUpload', () => {
  test('reserves the exact size and returns the file with its upload URL', async () => {
    const bodies: PutFileRequest[] = [];
    const files = new FilesNamespace(
      client({
        putPresignedUrl: async ({ body }: { body: PutFileRequest }) => {
          bodies.push(body);
          return {
            data: {
              id: ID,
              upload_url: 'https://bucket.example/upload?signature',
              file_location: `${STATIC_FILES}/file/${ID}`,
            },
          };
        },
      }),
    );

    const { file, uploadUrl } = await files.createUpload({
      fileName: 'walkthrough.mp4',
      contentType: 'video/mp4',
      contentLength: 20066187,
    });

    expect(bodies).toEqual([
      {
        file_name: 'walkthrough.mp4',
        content_type: 'video/mp4',
        content_length: 20066187,
      },
    ]);
    expect(uploadUrl).toBe('https://bucket.example/upload?signature');
    expect(file.asVideo({ width: 1080, height: 1920 }).toJSON()).toEqual({
      id: ID,
      url: `${STATIC_FILES}/file/${ID}`,
      width: 1080,
      height: 1920,
    });
    expect(file.asImage().id).toBe(ID);
  });
});
