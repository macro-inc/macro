import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenErrorCode,
  type FetchWithTokenInit,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import {
  type ObjectLike,
  type ResultError,
  ThrownResultError,
  thrownResultErrorHasCode,
} from '@core/util/result';
import { statusError } from '@core/util/safeFetch';
import type { OpenOfficeDocumentResponse } from '@service-storage/generated/schemas/openOfficeDocumentResponse';
import type { UploadOfficeAssetResponse } from '@service-storage/generated/schemas/uploadOfficeAssetResponse';
import { downloadExportedDocument } from '@service-storage/util/downloadExportedDocument';
import { type Result, ResultAsync } from 'neverthrow';

const dssHost = SERVER_HOSTS['document-storage-service'];

const DOC_BLOB_REF_PREFIX = 'doc:';
const SHA256_HEX_PATTERN = /^[0-9a-f]{64}$/;

const OPEN_RETRY_TIMEOUT_MS = 30_000;
const OPEN_RETRY_DEFAULT_MS = 1_000;
const OPEN_RETRY_MAX_MS = 5_000;
const OPEN_RETRY_MIN_MS = 100;

const EXPORT_RETRY_TIMEOUT_MS = 30_000;
const EXPORT_RETRY_DELAY_MS = 1_000;

export const XLSX_MIME =
  'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
export const XLSM_MIME = 'application/vnd.ms-excel.sheet.macroEnabled.12';
export const DOCX_MIME =
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
export const PPTX_MIME =
  'application/vnd.openxmlformats-officedocument.presentationml.presentation';

/**
 * Exact safe raster image MIME types allowed for inline rendering, mirroring
 * `crates/office/office_runtime/inbound/src/media_policy.rs`.
 * NEVER includes `image/svg+xml`, `text/html`, or other scriptable formats.
 */
export const SAFE_INLINE_RASTER_IMAGE_TYPES = new Set([
  'image/png',
  'image/jpeg',
  'image/gif',
  'image/webp',
  'image/bmp',
  'image/avif',
  'image/x-icon',
]);

/**
 * Full safe inline media allowlist matching backend `media_policy.rs`.
 */
export const SAFE_INLINE_MEDIA_TYPES = new Set([
  ...SAFE_INLINE_RASTER_IMAGE_TYPES,
  'audio/mpeg',
  'audio/mp4',
  'audio/wav',
  'audio/ogg',
  'video/mp4',
  'video/webm',
]);

type OfficeRetryErrorCode = 'OFFICE_PENDING';

type OfficeRuntimeFetch<TResponse = ObjectLike | Uint8Array | null> = <
  T extends ObjectLike | Uint8Array | null = TResponse extends
    | ObjectLike
    | Uint8Array
    | null
    ? TResponse
    : never,
  CustomErrorCode extends string = never,
>(
  input: RequestInfo,
  init?: FetchWithTokenInit<CustomErrorCode>
) => Promise<
  Result<T, ResultError<FetchWithTokenErrorCode | CustomErrorCode>[]>
>;

export type OfficeAssetObjectUrl = {
  url: string;
  blob: Blob;
  revoke: () => void;
};

export type OfficeExportResult = {
  bytes: Uint8Array;
  filename: string;
  mimeType: string;
};

function normalizeMediaType(contentType: string | null | undefined): string {
  if (!contentType) return '';
  return contentType.split(';')[0].trim().toLowerCase();
}

/**
 * Returns `true` strictly when `contentType` is in the backend-aligned safe
 * raster image allowlist (never `image/svg+xml`, `text/html`, etc.).
 */
export function isSafeInlineRasterImageType(
  contentType: string | null | undefined
): boolean {
  return SAFE_INLINE_RASTER_IMAGE_TYPES.has(normalizeMediaType(contentType));
}

/**
 * Clamps an untrusted content type (e.g. from collaborative Loro `opcAssets`)
 * against the backend `media_policy.rs` inline allowlist, forcing everything
 * else (including `image/svg+xml` and `text/html`) to `application/octet-stream`.
 */
export function sanitizeInlineAssetContentType(
  contentType: string | null | undefined
): string {
  const normalized = normalizeMediaType(contentType);
  return SAFE_INLINE_MEDIA_TYPES.has(normalized)
    ? normalized
    : 'application/octet-stream';
}

function bytesMatchSafeRasterImage(bytes: Uint8Array): boolean {
  if (bytes.byteLength < 4) return false;
  // PNG: 89 50 4E 47
  if (
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47
  ) {
    return true;
  }
  // JPEG: FF D8 FF
  if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return true;
  }
  // GIF: 47 49 46 38 ("GIF8")
  if (
    bytes[0] === 0x47 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x38
  ) {
    return true;
  }
  // BMP: 42 4D ("BM")
  if (bytes[0] === 0x42 && bytes[1] === 0x4d) {
    return true;
  }
  // ICO: 00 00 01 00
  if (
    bytes[0] === 0x00 &&
    bytes[1] === 0x00 &&
    bytes[2] === 0x01 &&
    bytes[3] === 0x00
  ) {
    return true;
  }
  // WEBP: RIFF....WEBP
  if (
    bytes.byteLength >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  ) {
    return true;
  }
  // AVIF: ....ftyp(avif|avis)
  if (
    bytes.byteLength >= 12 &&
    bytes[4] === 0x66 &&
    bytes[5] === 0x74 &&
    bytes[6] === 0x79 &&
    bytes[7] === 0x70 &&
    bytes[8] === 0x61 &&
    bytes[9] === 0x76 &&
    bytes[10] === 0x69 &&
    (bytes[11] === 0x66 || bytes[11] === 0x73)
  ) {
    return true;
  }
  return false;
}

/**
 * Resolves a safe Blob MIME type for fetched office asset bytes. Even if a
 * collaborator spoofed `opcAssets.content_type` as `image/png` for an uploaded
 * SVG or HTML blob, byte-signature verification forces `application/octet-stream`.
 */
export function resolveSafeAssetBlobType(
  requestedContentType: string | null | undefined,
  bytes: Uint8Array
): string {
  const sanitized = sanitizeInlineAssetContentType(requestedContentType);
  if (
    SAFE_INLINE_RASTER_IMAGE_TYPES.has(sanitized) &&
    !bytesMatchSafeRasterImage(bytes)
  ) {
    return 'application/octet-stream';
  }
  return sanitized;
}

/**
 * Extracts and validates the 64-character lowercase hexadecimal SHA-256 digest
 * from either a `doc:<sha256>` blob reference or a raw SHA-256 digest.
 */
export function extractOfficeAssetSha256(blobRefOrSha256: string): string {
  const trimmed = blobRefOrSha256.trim();
  const sha256 = trimmed.startsWith(DOC_BLOB_REF_PREFIX)
    ? trimmed.slice(DOC_BLOB_REF_PREFIX.length)
    : trimmed;

  if (!SHA256_HEX_PATTERN.test(sha256)) {
    throw new Error(
      'Invalid office asset reference: expected 64-character lowercase hex SHA-256.'
    );
  }

  return sha256;
}

/**
 * Parses an HTTP `Retry-After` header (delta-seconds or HTTP-date) into a
 * bounded millisecond delay.
 */
export function parseRetryAfterMs(
  headerValue: string | null | undefined,
  defaultMs = OPEN_RETRY_DEFAULT_MS,
  nowMs: number = Date.now()
): number {
  const raw = headerValue?.trim();
  if (!raw) return defaultMs;

  if (/^\d+(?:\.\d+)?$/.test(raw)) {
    const seconds = Number(raw);
    if (Number.isFinite(seconds)) {
      return Math.min(
        OPEN_RETRY_MAX_MS,
        Math.max(OPEN_RETRY_MIN_MS, Math.round(seconds * 1_000))
      );
    }
  }

  const timestamp = Date.parse(raw);
  if (Number.isFinite(timestamp)) {
    const delta = timestamp - nowMs;
    return Math.min(OPEN_RETRY_MAX_MS, Math.max(OPEN_RETRY_MIN_MS, delta));
  }

  return defaultMs;
}

/** Abort-aware sleep so cancelled opens/exports settle immediately. */
export function sleepAbortable(
  ms: number,
  signal?: AbortSignal
): Promise<void> {
  if (signal?.aborted) {
    return Promise.reject(
      signal.reason ?? new DOMException('Aborted', 'AbortError')
    );
  }
  return new Promise((resolve, reject) => {
    const onAbort = () => {
      clearTimeout(timer);
      reject(signal?.reason ?? new DOMException('Aborted', 'AbortError'));
    };
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

function officeExportFormat(fileType: string | null | undefined): {
  extension: string;
  mimeType: string;
} {
  const normalized = (fileType ?? '').trim().toLowerCase();
  if (normalized === 'xlsm') {
    return { extension: 'xlsm', mimeType: XLSM_MIME };
  }
  if (normalized === 'docx') {
    return { extension: 'docx', mimeType: DOCX_MIME };
  }
  if (normalized === 'pptx') {
    return { extension: 'pptx', mimeType: PPTX_MIME };
  }
  return { extension: 'xlsx', mimeType: XLSX_MIME };
}

function buildOfficeUrl(path: string, baseHost = dssHost): string {
  return `${baseHost}${path}`;
}

export type OpenOfficeDocumentOptions = {
  signal?: AbortSignal;
  timeoutMs?: number;
  defaultRetryDelayMs?: number;
};

export type OpenOfficeDocumentDeps = {
  fetch: (
    input: RequestInfo,
    init?: FetchWithTokenInit<OfficeRetryErrorCode>
  ) => Promise<
    Result<
      OpenOfficeDocumentResponse,
      ResultError<FetchWithTokenErrorCode | OfficeRetryErrorCode>[]
    >
  >;
  sleep: (ms: number, signal?: AbortSignal) => Promise<void>;
  now: () => number;
  baseHost?: string;
};

/**
 * Opens an Office document via `POST /documents/{document_id}/office/open`,
 * lazily upgrading legacy S3 archives into a live Loro room while retrying
 * bounded 409 responses that carry a `Retry-After` header.
 */
export async function openOfficeDocumentWith(
  documentId: string,
  deps: OpenOfficeDocumentDeps,
  options: OpenOfficeDocumentOptions = {}
): Promise<OpenOfficeDocumentResponse> {
  const timeoutMs = options.timeoutMs ?? OPEN_RETRY_TIMEOUT_MS;
  const defaultRetryDelayMs =
    options.defaultRetryDelayMs ?? OPEN_RETRY_DEFAULT_MS;
  const deadline = deps.now() + timeoutMs;
  const url = buildOfficeUrl(
    `/documents/${encodeURIComponent(documentId)}/office/open`,
    deps.baseHost
  );

  for (;;) {
    options.signal?.throwIfAborted();
    let retryAfterMs: number | undefined;

    const result = await deps.fetch(url, {
      method: 'POST',
      signal: options.signal,
      trace: { expectedStatusCodes: [409] },
      errorResponseHandler: async (response) => {
        if (response.status === 409) {
          const retryAfter = response.headers.get('Retry-After');
          if (retryAfter !== null) {
            retryAfterMs = parseRetryAfterMs(
              retryAfter,
              defaultRetryDelayMs,
              deps.now()
            );
            return {
              code: 'OFFICE_PENDING',
              message:
                'Office document is busy or still preparing; retry shortly.',
            };
          }
        }
        return statusError(response.status);
      },
    });

    if (result.isOk()) return result.value;

    const isPending = result.error.some(
      (error) => error.code === 'OFFICE_PENDING'
    );
    if (!isPending) {
      throw new ThrownResultError(result.error);
    }

    const remainingMs = deadline - deps.now();
    if (remainingMs <= 0) {
      throw new ThrownResultError([
        {
          code: 'CONFLICT',
          message: 'Timed out waiting for Office document preparation.',
        },
      ]);
    }

    await deps.sleep(
      Math.min(retryAfterMs ?? defaultRetryDelayMs, remainingMs),
      options.signal
    );
    options.signal?.throwIfAborted();
  }
}

/**
 * Opens an Office document via `POST /documents/{document_id}/office/open`.
 * Safe to call repeatedly: already-synced rooms return immediately.
 */
export function openOfficeDocument(
  documentId: string,
  options?: OpenOfficeDocumentOptions
): Promise<OpenOfficeDocumentResponse> {
  const openFetch: OpenOfficeDocumentDeps['fetch'] = (input, init) =>
    fetchWithToken<OpenOfficeDocumentResponse, OfficeRetryErrorCode>(
      input,
      init
    );
  return openOfficeDocumentWith(
    documentId,
    {
      fetch: openFetch,
      sleep: sleepAbortable,
      now: Date.now,
    },
    options
  );
}

export type FetchOfficeAssetOptions = {
  signal?: AbortSignal;
  contentType?: string;
};

/**
 * Fetches a private document-scoped Office binary asset via authenticated
 * `GET /documents/{document_id}/office/assets/{sha256}` and clamps its Blob
 * MIME type to the safe inline allowlist (with raster magic-byte verification)
 * so untrusted Loro metadata can never produce an executable same-origin Blob.
 */
export async function fetchOfficeAssetBlobWith(
  documentId: string,
  blobRefOrSha256: string,
  deps: {
    fetch: (
      input: RequestInfo,
      init?: FetchWithTokenInit
    ) => Promise<Result<Uint8Array, ResultError<FetchWithTokenErrorCode>[]>>;
    baseHost?: string;
  },
  options: FetchOfficeAssetOptions = {}
): Promise<Blob> {
  const sha256 = extractOfficeAssetSha256(blobRefOrSha256);
  const url = buildOfficeUrl(
    `/documents/${encodeURIComponent(documentId)}/office/assets/${sha256}`,
    deps.baseHost
  );

  const result = await deps.fetch(url, {
    method: 'GET',
    signal: options.signal,
  });

  if (result.isErr()) {
    throw new ThrownResultError(result.error);
  }

  const safeType = resolveSafeAssetBlobType(options.contentType, result.value);
  return new Blob([result.value.slice().buffer], { type: safeType });
}

export function fetchOfficeAssetBlob(
  documentId: string,
  blobRefOrSha256: string,
  options?: FetchOfficeAssetOptions
): Promise<Blob> {
  const assetFetch: OfficeRuntimeFetch<Uint8Array> = fetchWithToken;
  return fetchOfficeAssetBlobWith(
    documentId,
    blobRefOrSha256,
    { fetch: (input, init) => assetFetch<Uint8Array>(input, init) },
    options
  );
}

/**
 * Fetches an authenticated Office binary asset and wraps it in a browser
 * `objectURL` with an idempotent `revoke()` handle for deterministic cleanup.
 */
export async function createOfficeAssetObjectUrl(
  documentId: string,
  blobRefOrSha256: string,
  options?: FetchOfficeAssetOptions
): Promise<OfficeAssetObjectUrl> {
  const blob = await fetchOfficeAssetBlob(documentId, blobRefOrSha256, options);
  const url = URL.createObjectURL(blob);
  let revoked = false;
  return {
    url,
    blob,
    revoke() {
      if (revoked) return;
      revoked = true;
      URL.revokeObjectURL(url);
    },
  };
}

export type UploadOfficeAssetOptions = {
  signal?: AbortSignal;
};

/**
 * Uploads raw binary media bytes to `POST /documents/{document_id}/office/assets`
 * and returns its verified `doc:<sha256>` descriptor. Never stores base64 in Loro.
 */
export async function uploadOfficeAssetWith(
  documentId: string,
  fileOrBlob: Blob | Uint8Array,
  contentType: string | undefined,
  deps: {
    fetch: (
      input: RequestInfo,
      init?: FetchWithTokenInit
    ) => Promise<
      Result<UploadOfficeAssetResponse, ResultError<FetchWithTokenErrorCode>[]>
    >;
    baseHost?: string;
  },
  options: UploadOfficeAssetOptions = {}
): Promise<UploadOfficeAssetResponse> {
  const resolvedType = (
    contentType ||
    (fileOrBlob instanceof Blob ? fileOrBlob.type : '') ||
    'application/octet-stream'
  ).trim();

  const body =
    fileOrBlob instanceof Uint8Array
      ? fileOrBlob
      : new Uint8Array(await fileOrBlob.arrayBuffer());

  if (body.byteLength === 0) {
    throw new Error('Cannot upload an empty office asset.');
  }

  const url = buildOfficeUrl(
    `/documents/${encodeURIComponent(documentId)}/office/assets`,
    deps.baseHost
  );

  const result = await deps.fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': resolvedType },
    body: body.slice().buffer,
    signal: options.signal,
  });

  if (result.isErr()) {
    throw new ThrownResultError(result.error);
  }

  return result.value;
}

export function uploadOfficeAsset(
  documentId: string,
  fileOrBlob: Blob | Uint8Array,
  contentType?: string,
  options?: UploadOfficeAssetOptions
): Promise<UploadOfficeAssetResponse> {
  return uploadOfficeAssetWith(
    documentId,
    fileOrBlob,
    contentType,
    {
      fetch: (input, init) =>
        fetchWithToken<UploadOfficeAssetResponse>(input, init),
    },
    options
  );
}

export type DownloadOfficeExportOptions = {
  signal?: AbortSignal;
  fileType?: string | null;
  timeoutMs?: number;
  retryDelayMs?: number;
};

function formatOfficeFilename(
  fallbackFilename: string,
  extension: string
): string {
  const base = fallbackFilename.trim() || 'Spreadsheet';
  const suffix = `.${extension}`;
  return base.toLowerCase().endsWith(suffix) ? base : `${base}${suffix}`;
}

export async function downloadOfficeExportWith(
  documentId: string,
  fallbackFilename: string,
  deps: {
    downloadExported: (args: { documentId: string }) => Promise<Uint8Array>;
    sleep: (ms: number, signal?: AbortSignal) => Promise<void>;
    now: () => number;
  },
  options: DownloadOfficeExportOptions = {}
): Promise<OfficeExportResult> {
  const timeoutMs = options.timeoutMs ?? EXPORT_RETRY_TIMEOUT_MS;
  const retryDelayMs = options.retryDelayMs ?? EXPORT_RETRY_DELAY_MS;
  const deadline = deps.now() + timeoutMs;
  const { extension, mimeType } = officeExportFormat(options.fileType);
  const filename = formatOfficeFilename(fallbackFilename, extension);

  for (;;) {
    options.signal?.throwIfAborted();
    const bytes = await ResultAsync.fromPromise(
      deps.downloadExported({ documentId }),
      (error) => error
    );
    if (bytes.isOk()) {
      return { bytes: bytes.value, filename, mimeType };
    }
    const processing = thrownResultErrorHasCode(bytes.error, 'CONFLICT');
    if (!processing || deps.now() >= deadline) {
      throw bytes.error;
    }
    await deps.sleep(retryDelayMs, options.signal);
    options.signal?.throwIfAborted();
  }
}

/**
 * Downloads a full-parity Office export from `GET /documents/{document_id}/export`,
 * preserving `.xlsx` / `.xlsm` (or `.docx` / `.pptx`) filename extension and MIME type.
 */
export function downloadOfficeExport(
  documentId: string,
  fallbackFilename: string,
  options?: DownloadOfficeExportOptions
): Promise<OfficeExportResult> {
  return downloadOfficeExportWith(
    documentId,
    fallbackFilename,
    {
      downloadExported: downloadExportedDocument,
      sleep: sleepAbortable,
      now: Date.now,
    },
    options
  );
}
