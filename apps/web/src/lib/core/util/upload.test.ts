import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  analyticsTrack: vi.fn(),
  dssUpload: vi.fn(),
  toastFailure: vi.fn(),
  DocumentNameTooLongError: class DocumentNameTooLongError extends Error {
    constructor(public readonly maxLength?: number) {
      super('Document name too long');
      this.name = 'DocumentNameTooLongError';
    }
  },
  DesktopUploadCopyError: class DesktopUploadCopyError extends Error {
    constructor() {
      super('Could not prepare this file for upload. Try again.');
      this.name = 'DesktopUploadCopyError';
    }
  },
}));
vi.mock('@app/lib/analytics', () => ({
  analytics: { track: mocks.analyticsTrack },
}));
vi.mock('@core/client/zipWorkerClient', () => ({
  DirectoryFileCountExceededError: class extends Error {},
  DirectoryFileSizeExceededError: class extends Error {},
  handleFoldersInput: vi.fn(),
  zipFiles: vi.fn(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: mocks.toastFailure },
}));
vi.mock('@core/heic/service', () => ({
  heicConversionService: { canConvert: () => false },
}));
vi.mock('@core/mobile/nativeStagedUpload', () => ({
  DesktopUploadCopyError: mocks.DesktopUploadCopyError,
  getNativeStagedUpload: () => undefined,
}));
vi.mock('@queries/auth', () => ({ invalidateUserQuota: async () => {} }));
vi.mock('@service-storage/util/upload', () => ({
  DocumentNameTooLongError: mocks.DocumentNameTooLongError,
  upload: mocks.dssUpload,
}));

import { NativeRequestTooLargeError } from '@core/util/platformFetch';
import { ThrownResultError } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { classifyUploadError, uploadFiles } from './upload';

let telemetryError: ReturnType<typeof vi.spyOn>;

function sized(name: string, type: string, size: number) {
  const file = new File([], name, { type });
  Object.defineProperty(file, 'size', { value: size });
  return file;
}

beforeEach(() => {
  vi.resetAllMocks();
  telemetryError = vi.spyOn(Telemetry, 'error').mockImplementation(() => {});
  mocks.dssUpload.mockImplementation(async (file: File) => ({
    type: 'folder',
    name: file.name,
    requestId: 'request',
    projectId: Promise.resolve('project'),
  }));
});

it('uploads a folder zip larger than the single-file limit', async () => {
  const zip = sized('Archive.zip', 'application/zip', 2_500_000_000);

  const [result] = await uploadFiles([{ file: zip, isFolder: true }], 'dss');

  expect(result.failed).toBe(false);
  expect(mocks.dssUpload).toHaveBeenCalledWith(
    zip,
    expect.objectContaining({ unzipFolder: true })
  );
});

it('still refuses a single file larger than 2 GB', async () => {
  const pdf = sized('Scan.pdf', 'application/pdf', 2_500_000_000);

  await expect(uploadFiles([pdf], 'dss')).rejects.toThrow(
    'exceeds the size limit of 2 GB'
  );
  expect(mocks.dssUpload).not.toHaveBeenCalled();
});

describe('DSS upload failure reporting', () => {
  const docx = () =>
    sized(
      'Quarterly Report.docx',
      'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      1024
    );

  it('tracks HTTP status and shows a retryable server message without logging file names', async () => {
    mocks.dssUpload.mockRejectedValue(
      new ThrownResultError([
        { code: 'SERVER_ERROR', message: 'Upload failed', status: 503 },
      ])
    );

    const [result] = await uploadFiles([docx()], 'dss');

    expect(result.failed).toBe(true);
    expect(mocks.analyticsTrack).toHaveBeenCalledWith('upload_error', {
      type: 'UploadError',
      destination: 'dss',
      reason: 'http',
      httpStatus: 503,
    });
    expect(telemetryError).toHaveBeenCalledWith('upload_error', {
      surface: 'upload',
      'upload.destination': 'dss',
      'upload.reason': 'http',
      'upload.http_status': 503,
    });
    expect(mocks.toastFailure).toHaveBeenCalledWith(
      "Couldn't upload Quarterly Report due to a server error. Try again in a moment."
    );
    const logged = JSON.stringify([
      mocks.analyticsTrack.mock.calls,
      telemetryError.mock.calls,
    ]);
    expect(logged).not.toContain('Quarterly Report');
  });

  it('tracks network failures and advises checking the connection', async () => {
    mocks.dssUpload.mockRejectedValue(new TypeError('Failed to upload file'));

    const [result] = await uploadFiles([docx()], 'dss');

    expect(result.failed).toBe(true);
    expect(mocks.analyticsTrack).toHaveBeenCalledWith('upload_error', {
      type: 'UploadError',
      destination: 'dss',
      reason: 'network',
    });
    expect(mocks.toastFailure).toHaveBeenCalledWith(
      "Couldn't upload Quarterly Report. Check your connection and try again."
    );
  });

  it('tracks Tauri scope denials without leaking the presigned URL or signature', async () => {
    mocks.dssUpload.mockRejectedValue(
      'url not allowed on the configured scope: https://docx-upload-prod.s3.us-east-1.amazonaws.com/user/doc/1.docx?X-Amz-Signature=secret-sig'
    );

    const [result] = await uploadFiles([docx()], 'dss');

    expect(result.failed).toBe(true);
    expect(mocks.analyticsTrack).toHaveBeenCalledWith('upload_error', {
      type: 'UploadError',
      destination: 'dss',
      reason: 'scope_denied',
    });
    expect(telemetryError).toHaveBeenCalledWith('upload_error', {
      surface: 'upload',
      'upload.destination': 'dss',
      'upload.reason': 'scope_denied',
    });
    expect(mocks.toastFailure).toHaveBeenCalledWith(
      "Couldn't upload Quarterly Report from this app version. Update Macro, or upload it from your browser."
    );
    const logged = JSON.stringify([
      mocks.analyticsTrack.mock.calls,
      telemetryError.mock.calls,
    ]);
    expect(logged).not.toContain('secret-sig');
    expect(logged).not.toContain('docx-upload-prod');
    expect(logged).not.toContain('Quarterly Report');
  });

  it('preserves name-too-long copy when DSS rejects an over-length name', async () => {
    mocks.dssUpload.mockRejectedValue(new mocks.DocumentNameTooLongError(200));

    const [result] = await uploadFiles([docx()], 'dss');

    expect(result.failed).toBe(true);
    expect(mocks.analyticsTrack).toHaveBeenCalledWith('upload_error', {
      type: 'UploadError',
      destination: 'dss',
      reason: 'name_too_long',
    });
    expect(mocks.toastFailure).toHaveBeenCalledWith(
      'Name too long (max 200 characters)'
    );
  });
});

describe('classifyUploadError', () => {
  it('classifies structured HTTP, network, abort, and client upload errors', () => {
    expect(
      classifyUploadError(
        new ThrownResultError([
          { code: 'HTTP_ERROR', message: 'HTTP error! status: 413' },
        ])
      )
    ).toEqual({ reason: 'http', httpStatus: 413 });
    expect(
      classifyUploadError(
        new ThrownResultError([
          { code: 'UNAUTHORIZED', message: 'Unauthorized access' },
        ])
      )
    ).toEqual({ reason: 'http', httpStatus: 401 });
    expect(
      classifyUploadError(
        new ThrownResultError([
          { code: 'NETWORK_ERROR', message: 'Network error occurred' },
        ])
      )
    ).toEqual({ reason: 'network' });
    expect(
      classifyUploadError(
        new ThrownResultError([
          {
            code: 'DOCX_UPLOAD_JOB_FAILED',
            message: 'Failed to upload docx file',
          },
        ])
      )
    ).toEqual({ reason: 'docx_job_failed' });
    expect(
      classifyUploadError(new DOMException('Aborted', 'AbortError'))
    ).toEqual({ reason: 'aborted' });
    expect(
      classifyUploadError(new NativeRequestTooLargeError(70_000_000))
    ).toEqual({ reason: 'native_request_too_large' });
    expect(classifyUploadError(new mocks.DesktopUploadCopyError())).toEqual({
      reason: 'desktop_copy_failed',
    });
    expect(classifyUploadError(new Error('unexpected'))).toEqual({
      reason: 'unknown',
    });
  });
});
