import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  DESKTOP_COPY_CHUNK_BYTES,
  DesktopUploadCopyError,
  getNativeStagedUpload,
  getNativeStagedUploadChecksum,
  NATIVE_UPLOAD_MIN_BYTES,
  type NativeStagedUpload,
  stageForNativeUpload,
  uploadNativeStagedFileToPresignedUrl,
} from './nativeStagedUpload';

const native = vi.hoisted(() => ({
  tauri: true,
  desktop: true,
  invoke:
    vi.fn<
      (command: string, args?: unknown, options?: unknown) => Promise<unknown>
    >(),
}));
const spans = vi.hoisted(() => [] as { name: string; attrs: object }[]);

vi.mock('@tauri-apps/api/core', () => ({
  invoke: native.invoke,
  convertFileSrc: (path: string) => `asset://${path}`,
  Channel: class<T> {
    onmessage: (message: T) => void = () => {};
  },
}));
vi.mock('@core/util/platform', () => ({
  isTauri: () => native.tauri,
  isDesktopPlatform: () => native.desktop,
}));
vi.mock('@core/util/hashFile', () => ({ hashFile: vi.fn() }));
vi.mock('@core/util/hash', () => ({ contentHash: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    warn: vi.fn(),
    error: vi.fn(),
    span: async (
      name: string,
      operation: (span: {
        setAttr: (key: string, value: unknown) => void;
      }) => Promise<unknown>
    ) => {
      const attrs: Record<string, unknown> = {};
      spans.push({ name, attrs });
      return operation({ setAttr: (key, value) => (attrs[key] = value) });
    },
  },
}));

// jsdom's Blob has no arrayBuffer(); the copy reads chunks with it.
if (!Blob.prototype.arrayBuffer) {
  Blob.prototype.arrayBuffer = function (this: Blob) {
    return new Promise<ArrayBuffer>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as ArrayBuffer);
      reader.onerror = () => reject(reader.error);
      reader.readAsArrayBuffer(this);
    });
  };
}

/** A File reporting `size` bytes without allocating them. */
function largeFile(name: string, size: number, lastModified = 1_700_000_000) {
  return new File([new ArrayBuffer(size)], name, {
    type: 'video/mp4',
    lastModified,
  });
}

const STAGED = {
  token: 'desktop-file-0123',
  name: 'clip.mp4',
  mimeType: 'video/mp4',
  size: NATIVE_UPLOAD_MIN_BYTES,
  lastModified: 1_700_000_000,
  previewPath: null,
};

beforeEach(() => {
  native.tauri = true;
  native.desktop = true;
  native.invoke.mockReset();
  spans.length = 0;
});

describe('stageForNativeUpload', () => {
  it('registers a large dropped file with Rust and tags it', async () => {
    native.invoke.mockResolvedValue(STAGED);
    const file = largeFile('clip.mp4', NATIVE_UPLOAD_MIN_BYTES);

    const staged = await stageForNativeUpload(file);

    expect(native.invoke).toHaveBeenCalledWith('stage_desktop_upload_file', {
      name: 'clip.mp4',
      size: NATIVE_UPLOAD_MIN_BYTES,
      lastModified: 1_700_000_000,
    });
    expect(staged).toMatchObject({
      source: 'desktop-file',
      token: 'desktop-file-0123',
      size: NATIVE_UPLOAD_MIN_BYTES,
      previewSrc: undefined,
    });
    expect(getNativeStagedUpload(file)).toBe(staged);
    expect(spans).toEqual([
      {
        name: 'file_upload.stage',
        attrs: {
          'file_upload.bytes': NATIVE_UPLOAD_MIN_BYTES,
          'file_upload.outcome': 'staged',
        },
      },
    ]);
  });

  it.each([
    ['a small file', true, true, NATIVE_UPLOAD_MIN_BYTES - 1],
    ['the web', false, false, NATIVE_UPLOAD_MIN_BYTES],
    ['a mobile app', true, false, NATIVE_UPLOAD_MIN_BYTES],
  ])('leaves %s to the JS upload', async (_, tauri, desktop, size) => {
    native.tauri = tauri;
    native.desktop = desktop;

    await expect(
      stageForNativeUpload(largeFile('clip.mp4', size))
    ).resolves.toBeUndefined();
    expect(native.invoke).not.toHaveBeenCalled();
  });

  it('copies a file Rust can not place into the app in raw chunks', async () => {
    const copy = { ...STAGED, token: 'desktop-file-copy' };
    let written = 0;
    native.invoke.mockImplementation(async (command) => {
      if (command === 'stage_desktop_upload_file') return null;
      if (command === 'begin_desktop_upload_copy') return copy;
      written += DESKTOP_COPY_CHUNK_BYTES;
      return written;
    });
    const file = largeFile('clip.mov', NATIVE_UPLOAD_MIN_BYTES);

    const staged = await stageForNativeUpload(file);

    expect(staged).toMatchObject({
      source: 'desktop-file',
      token: 'desktop-file-copy',
    });
    expect(native.invoke).toHaveBeenCalledWith('begin_desktop_upload_copy', {
      name: 'clip.mov',
      size: NATIVE_UPLOAD_MIN_BYTES,
    });
    const chunks = native.invoke.mock.calls.filter(
      ([command]) => command === 'append_desktop_upload_copy'
    );
    expect(
      chunks.map(([, bytes, options]) => [
        bytes instanceof Uint8Array ? bytes.byteLength : undefined,
        options,
      ])
    ).toEqual(
      [0, DESKTOP_COPY_CHUNK_BYTES].map((offset) => [
        DESKTOP_COPY_CHUNK_BYTES,
        {
          headers: {
            'x-desktop-upload-token': 'desktop-file-copy',
            'x-desktop-upload-offset': String(offset),
          },
        },
      ])
    );
    expect(spans[0].attrs).toMatchObject({
      'file_upload.outcome': 'copied',
    });
  });

  it('leaves an unmatched file to the JS upload on a native build without copying', async () => {
    native.invoke.mockImplementation(async (command) => {
      if (command === 'begin_desktop_upload_copy')
        throw 'Command begin_desktop_upload_copy not found';
      return null;
    });
    const file = largeFile('clip.mov', NATIVE_UPLOAD_MIN_BYTES);

    await expect(stageForNativeUpload(file)).resolves.toBeUndefined();
    expect(spans[0].attrs).toMatchObject({
      'file_upload.outcome': 'unmatched',
    });
  });

  it.each([
    ['an append error', async () => Promise.reject('disk full')],
    ['a short write', async () => 1],
  ])(
    'fails the upload on %s instead of taking the JS path',
    async (_, append) => {
      native.invoke.mockImplementation(async (command) => {
        if (command === 'stage_desktop_upload_file') return null;
        if (command === 'begin_desktop_upload_copy') return STAGED;
        return append();
      });
      const file = largeFile('clip.mov', NATIVE_UPLOAD_MIN_BYTES);

      await expect(stageForNativeUpload(file)).rejects.toBeInstanceOf(
        DesktopUploadCopyError
      );
      expect(getNativeStagedUpload(file)).toBeUndefined();
      expect(spans[0].attrs).toMatchObject({
        'file_upload.outcome': 'copy_failed',
      });
    }
  );

  it('falls back on a native build without desktop staging', async () => {
    native.invoke.mockRejectedValue(
      'Command stage_desktop_upload_file not found'
    );
    const file = largeFile('clip.mp4', NATIVE_UPLOAD_MIN_BYTES);

    await expect(stageForNativeUpload(file)).resolves.toBeUndefined();
    expect(spans[0].attrs).toMatchObject({
      'file_upload.outcome': 'unavailable',
    });
  });

  it('keeps an existing tag', async () => {
    native.invoke.mockResolvedValue(STAGED);
    const file = largeFile('clip.mp4', NATIVE_UPLOAD_MIN_BYTES);
    const first = await stageForNativeUpload(file);

    await expect(stageForNativeUpload(file)).resolves.toBe(first);
    expect(native.invoke).toHaveBeenCalledOnce();
  });
});

describe('desktop file checksums', () => {
  it('asks Rust each time, which hashes again only after a change', async () => {
    native.invoke.mockResolvedValue('ab'.repeat(32));
    const staged: NativeStagedUpload = {
      source: 'desktop-file',
      token: 'desktop-file-0123',
      name: 'clip.mp4',
      mimeType: 'video/mp4',
      size: 5,
    };

    await expect(getNativeStagedUploadChecksum(staged)).resolves.toBe(
      'ab'.repeat(32)
    );
    await getNativeStagedUploadChecksum(staged);
    expect(native.invoke).toHaveBeenCalledTimes(2);
    expect(native.invoke).toHaveBeenCalledWith('hash_desktop_upload_file', {
      token: 'desktop-file-0123',
    });
    expect(staged.sha256).toBeUndefined();
  });
});

describe('uploadNativeStagedFileToPresignedUrl', () => {
  const file: NativeStagedUpload = {
    source: 'desktop-file',
    token: 'desktop-file-0123',
    name: 'clip.mp4',
    mimeType: 'video/mp4',
    size: 300,
  };

  type UploadArgs = {
    uploadId: string;
    onProgress: { onmessage: (message: { sent: number }) => void };
  };

  it('reports progress from the native channel', async () => {
    const sent: number[] = [];
    native.invoke.mockImplementation(async (_, args) => {
      const { onProgress } = args as UploadArgs;
      onProgress.onmessage({ sent: 100 });
      onProgress.onmessage({ sent: 300 });
    });

    await uploadNativeStagedFileToPresignedUrl(
      file,
      'https://storage.example/put',
      'c2hh',
      { onProgress: (bytes) => sent.push(bytes) }
    );

    expect(sent).toEqual([100, 300]);
    expect(native.invoke).toHaveBeenCalledWith(
      'upload_staged_file_to_presigned_url',
      expect.objectContaining({
        source: 'desktop-file',
        token: 'desktop-file-0123',
        uploadUrl: 'https://storage.example/put',
        checksumSha256: 'c2hh',
      })
    );
    expect(spans).toEqual([
      {
        name: 'file_upload.native_put',
        attrs: {
          'file_upload.source': 'desktop-file',
          'file_upload.bytes': 300,
          'file_upload.outcome': 'uploaded',
        },
      },
    ]);
  });

  it('cancels the native upload when the signal aborts', async () => {
    const controller = new AbortController();
    let rejectUpload: (reason: unknown) => void = () => {};
    native.invoke.mockImplementation((command) => {
      if (command === 'cancel_staged_upload') {
        rejectUpload('upload cancelled');
        return Promise.resolve();
      }
      return new Promise((_, reject) => {
        rejectUpload = reject;
      });
    });

    const upload = uploadNativeStagedFileToPresignedUrl(
      file,
      'https://storage.example/put',
      undefined,
      { signal: controller.signal }
    );
    await vi.waitFor(() => expect(native.invoke).toHaveBeenCalledOnce());
    controller.abort();

    await expect(upload).rejects.toMatchObject({ name: 'AbortError' });
    const { uploadId } = native.invoke.mock.calls[0][1] as UploadArgs;
    expect(native.invoke).toHaveBeenCalledWith('cancel_staged_upload', {
      uploadId,
    });
    expect(spans[0].attrs).toMatchObject({
      'file_upload.outcome': 'cancelled',
    });
  });

  it('passes a native failure on', async () => {
    native.invoke.mockRejectedValue('upload failed with HTTP 403');

    await expect(
      uploadNativeStagedFileToPresignedUrl(file, 'https://storage.example/put')
    ).rejects.toBe('upload failed with HTTP 403');
    expect(spans[0].attrs).toMatchObject({ 'file_upload.outcome': 'failed' });
  });
});
