import { invoke } from '@app/lib/tauri/invoke';
import { fireAndForget } from '@core/util/fireAndForget';
import { contentHash } from '@core/util/hash';
import { hashFile } from '@core/util/hashFile';
import { isDesktopPlatform, isTauri } from '@core/util/platform';
import { Telemetry } from '@macro-inc/observability';
import { Channel, convertFileSrc } from '@tauri-apps/api/core';
import { err, ok, type Result, ResultAsync } from 'neverthrow';

/**
 * Native staged upload bridge.
 *
 * Some iOS sources, like pasteboard images and photo-library media, stage
 * bytes on disk and hand JS a placeholder `File`. The desktop app registers
 * the files the user picks or drops (`desktop-file`) and pastes. Staging does
 * not start a network upload; the Rust upload starts later, after JS obtains a
 * presigned URL, and streams the file from disk.
 */

export type NativeStagedUploadSource =
  | 'pasteboard'
  | 'photo-library'
  | 'share'
  | 'desktop-file';

export type NativeStagedUploadData = {
  token: string | null;
  name: string | null;
  mimeType: string | null;
  size: number | null;
  previewPath: string | null;
  sha256?: string;
  /** Milliseconds since the epoch, for desktop files. */
  lastModified?: number | null;
};

/**
 * Desktop uploads at least this large go from Rust. The Tauri HTTP plugin
 * copies a request body into the renderer and across IPC as JSON, about 25
 * times its size in memory, so a large video crashed the app; below this the
 * copy is harmless.
 */
export const NATIVE_UPLOAD_MIN_BYTES = 16 * 1024 * 1024;

/**
 * Bytes per chunk when copying a file Rust can't place into the app. Each
 * chunk crosses IPC as a raw body, so only one chunk is in JS memory at once.
 */
export const DESKTOP_COPY_CHUNK_BYTES = 8 * 1024 * 1024;

/** What `cancel_staged_upload` makes the native upload reject with. */
const NATIVE_UPLOAD_CANCELLED = 'upload cancelled';

type NativeUploadProgress = { sent: number; total: number };

export type NativeStagedUpload = {
  source: NativeStagedUploadSource;
  token: string;
  name: string;
  mimeType: string;
  size: number;
  previewSrc?: string;
  sha256?: string;
};

const nativeStagedUploads = new WeakMap<File, NativeStagedUpload>();

export function createNativeStagedUploadFile(
  source: NativeStagedUploadSource,
  media: NativeStagedUploadData
): File | null {
  const file = new File([], media.name ?? '', {
    type: media.mimeType ?? undefined,
    lastModified: media.lastModified ?? undefined,
  });
  return tagNativeStagedUpload(file, source, media) ? file : null;
}

/**
 * Marks `file` as staged natively, so uploads send the staged copy from Rust
 * instead of reading `file` into JS. Desktop tags the real pasted `File`, which
 * keeps its bytes for local previews.
 */
export function tagNativeStagedUpload(
  file: File,
  source: NativeStagedUploadSource,
  media: NativeStagedUploadData
): boolean {
  if (!media.token || !media.name || !media.mimeType || media.size == null) {
    return false;
  }

  nativeStagedUploads.set(file, {
    source,
    token: media.token,
    name: media.name,
    mimeType: media.mimeType,
    size: media.size,
    sha256: media.sha256,
    previewSrc: media.previewPath
      ? convertFileSrc(media.previewPath)
      : undefined,
  });
  return true;
}

export function getNativeStagedUpload(
  file: File
): NativeStagedUpload | undefined {
  return nativeStagedUploads.get(file);
}

async function cancelNativeUpload(uploadId: string) {
  const cancelled = await ResultAsync.fromPromise(
    invoke('cancel_staged_upload', { uploadId }),
    (error) => error
  );
  // Native builds before cancellation finish the upload anyway.
  if (cancelled.isErr()) {
    Telemetry.warn('file_upload.cancel_failed', {
      'file_upload.error': String(cancelled.error),
    });
  }
}

type NativeUploadOptions = {
  /** Cancels the native upload; it then rejects with the signal's reason. */
  signal?: AbortSignal;
  /** Bytes sent so far. Native builds older than progress never call it. */
  onProgress?: (sent: number) => void;
};

/**
 * Starts and awaits the Rust-side upload of a staged native file without
 * pulling the bytes through JS.
 */
export async function uploadNativeStagedFileToPresignedUrl(
  file: NativeStagedUpload,
  uploadUrl: string,
  checksumSha256?: string,
  options: NativeUploadOptions = {}
): Promise<void> {
  const { signal, onProgress } = options;
  signal?.throwIfAborted();
  await Telemetry.span('file_upload.native_put', async (span) => {
    span.setAttr('file_upload.source', file.source);
    span.setAttr('file_upload.bytes', file.size);
    const uploadId = crypto.randomUUID();
    // Channel messages and the command's result travel separately, so the
    // last report can land after the upload settled and its caller moved on.
    let settled = false;
    const progress = new Channel<NativeUploadProgress>();
    progress.onmessage = (message) => {
      if (!settled) onProgress?.(message.sent);
    };
    const cancel = () =>
      fireAndForget(cancelNativeUpload(uploadId), 'file-upload');
    signal?.addEventListener('abort', cancel, { once: true });
    const result = await ResultAsync.fromPromise(
      invoke('upload_staged_file_to_presigned_url', {
        source: file.source,
        token: file.token,
        uploadUrl,
        mimeType: file.mimeType,
        checksumSha256,
        uploadId,
        onProgress: progress,
      }),
      (error) => error
    );
    settled = true;
    signal?.removeEventListener('abort', cancel);
    if (result.isOk()) {
      span.setAttr('file_upload.outcome', 'uploaded');
      return;
    }
    if (result.error === NATIVE_UPLOAD_CANCELLED || signal?.aborted) {
      span.setAttr('file_upload.outcome', 'cancelled');
      throw signal?.reason ?? new DOMException('Aborted', 'AbortError');
    }
    span.setAttr('file_upload.outcome', 'failed');
    throw result.error;
  });
}

/** Native placeholders have no JS bytes; use their staged byte count for limits. */
export function getUploadFileSize(file: File): number {
  return getNativeStagedUpload(file)?.size ?? file.size;
}

/**
 * Android staging supplies a digest. The iOS plugins stage the original bytes
 * but no digest, so hash them through the asset protocol; this pulls the file
 * into JS memory once and caches the result for retries.
 */
export async function getNativeStagedUploadChecksum(
  file: NativeStagedUpload
): Promise<string> {
  if (file.source === 'desktop-file') {
    // Rust hashes the file where it is; it is never read into JS. Not cached
    // here: the user's file can change before a retry, and Rust hashes it
    // again when it has.
    return invoke<string>('hash_desktop_upload_file', { token: file.token });
  }
  if (file.sha256) return file.sha256;
  if (!file.previewSrc) throw new Error('Native attachment bytes unavailable');
  // Use the WebView's asset protocol, not the native HTTP client, for local files.
  const response = await fetch(file.previewSrc);
  if (!response.ok) throw new Error('Unable to read native attachment');
  const bytes = await response.arrayBuffer();
  if (bytes.byteLength !== file.size)
    throw new Error('Native attachment size mismatch');
  file.sha256 = await contentHash(bytes);
  return file.sha256;
}

/**
 * Either a browser file, which is the upload body itself rather than a copy
 * of its bytes, or a native staged file, with the fields uploads need.
 */
export type UploadSource =
  | { kind: 'file'; file: File; sha: string; size: number }
  | { kind: 'staged'; staged: NativeStagedUpload; sha: string; size: number };

export async function resolveUploadSource(
  file: File,
  onHashProgress?: (fraction: number) => void
): Promise<UploadSource> {
  const staged = await stageForNativeUpload(file);
  if (staged) {
    const sha = await getNativeStagedUploadChecksum(staged);
    return { kind: 'staged', staged, sha, size: staged.size };
  }
  return {
    kind: 'file',
    file,
    sha: await hashFile(file, onHashProgress),
    size: file.size,
  };
}

/**
 * The staged upload for `file`, staging it first when the desktop app holds a
 * large file the user dropped. Every desktop upload path calls this before it
 * sends, so a large `File` from a drop uploads from disk however it reached
 * the uploader. A large file no dropped path matches is copied into the app
 * in chunks first, and a failed copy throws `DesktopUploadCopyError`. Returns
 * undefined for a file that uploads from JS: small files, other platforms,
 * and native builds that predate desktop staging or copying.
 */
export async function stageForNativeUpload(
  file: File
): Promise<NativeStagedUpload | undefined> {
  const staged = getNativeStagedUpload(file);
  if (staged) return staged;
  if (!isTauri() || !isDesktopPlatform() || file.size < NATIVE_UPLOAD_MIN_BYTES)
    return undefined;
  return Telemetry.span('file_upload.stage', async (span) => {
    span.setAttr('file_upload.bytes', file.size);
    const result = await ResultAsync.fromPromise(
      invoke<NativeStagedUploadData | null>('stage_desktop_upload_file', {
        name: file.name,
        size: file.size,
        lastModified: file.lastModified,
      }),
      (error) => error
    );
    if (result.isErr()) {
      // `Command … not found` on native builds before desktop staging.
      span.setAttr('file_upload.outcome', 'unavailable');
      span.setAttr('file_upload.error', String(result.error));
      return undefined;
    }
    let media: NativeStagedUploadData | null | undefined = result.value;
    span.setAttr('file_upload.outcome', media ? 'staged' : 'unmatched');
    if (!media) {
      // No dropped path matched (the runtime missed or never reported the
      // drop). Sending the File through the HTTP plugin instead copies it
      // into the renderer as a JSON number array, which crashes the app.
      const copied = await copyForNativeUpload(file);
      if (copied.isErr()) {
        span.setAttr('file_upload.outcome', 'copy_failed');
        span.setAttr('file_upload.error', String(copied.error));
        throw new DesktopUploadCopyError(copied.error);
      }
      media = copied.value;
      span.setAttr('file_upload.outcome', media ? 'copied' : 'unmatched');
      if (!media) return undefined;
    }
    // Previews keep using the real File; only the upload goes through Rust.
    const tagged = tagNativeStagedUpload(file, 'desktop-file', {
      ...media,
      mimeType: file.type || media.mimeType,
      previewPath: null,
    });
    return tagged ? getNativeStagedUpload(file) : undefined;
  });
}

/**
 * Copying a dropped file into the desktop app failed. The upload fails rather
 * than falling back to the HTTP plugin, which crashes on a large body.
 */
export class DesktopUploadCopyError extends Error {
  constructor(readonly reason: unknown) {
    super('Could not prepare this file for upload. Try again.');
    this.name = 'DesktopUploadCopyError';
  }
}

/**
 * Copies `file` into the desktop app's cache in raw-binary chunks. Ok with
 * the registered copy, or Ok(undefined) on native builds without copying
 * (they keep the JS upload); Err when the copy failed.
 */
async function copyForNativeUpload(
  file: File
): Promise<Result<NativeStagedUploadData | undefined, unknown>> {
  const begun = await ResultAsync.fromPromise(
    invoke<NativeStagedUploadData>('begin_desktop_upload_copy', {
      name: file.name,
      size: file.size,
    }),
    (error) => error
  );
  if (begun.isErr()) {
    // `Command … not found` on native builds before copying.
    if (String(begun.error).includes('not found')) return ok(undefined);
    return err(begun.error);
  }
  const token = begun.value?.token;
  if (!token) return err(new Error('copy has no token'));
  for (let offset = 0; offset < file.size; offset += DESKTOP_COPY_CHUNK_BYTES) {
    const chunk = await ResultAsync.fromPromise(
      file.slice(offset, offset + DESKTOP_COPY_CHUNK_BYTES).arrayBuffer(),
      (error) => error
    ).andThen((bytes) =>
      ResultAsync.fromPromise(
        invoke<number>('append_desktop_upload_copy', new Uint8Array(bytes), {
          headers: {
            'x-desktop-upload-token': token,
            'x-desktop-upload-offset': String(offset),
          },
        }),
        (error) => error
      ).andThen((written) =>
        // A runtime that dropped part of the body reports fewer bytes.
        written === offset + bytes.byteLength
          ? ok(written)
          : err(
              new Error(
                `copy wrote ${written} bytes, expected ${offset + bytes.byteLength}`
              )
            )
      )
    );
    if (chunk.isErr()) return err(chunk.error);
  }
  return ok(begun.value);
}

/** S3 expects the native SHA-256 digest as base64 rather than hexadecimal. */
export function nativeUploadChecksum(sha256: string): string {
  if (!/^[a-f0-9]{64}$/i.test(sha256))
    throw new Error('Invalid staged file checksum');
  let binary = '';
  for (let index = 0; index < sha256.length; index += 2) {
    binary += String.fromCharCode(
      Number.parseInt(sha256.slice(index, index + 2), 16)
    );
  }
  return btoa(binary);
}
