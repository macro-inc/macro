/**
 * Unified Upload Module
 *
 * Centralizes all upload operations to DSS and Static File Service
 * with standardized validation, conversion, and error handling. Browser `File`s
 * stay as the public API; upload internals normalize them into `UploadFile`s
 * where native staged files need special handling.
 */

import { analytics } from '@app/lib/analytics';
import type { UploadErrorReason } from '@app/lib/analytics/app-events';
import { groupPickedFolderFiles } from '@core/client/folderUploadPaths';
import {
  DirectoryFileCountExceededError,
  DirectoryFileSizeExceededError,
  handleFoldersInput,
  zipFiles,
} from '@core/client/zipWorkerClient';
import { toast } from '@core/component/Toast/Toast';
import {
  blockAcceptedMimetypeToFileExtension,
  blockAcceptsFileExtension,
} from '@core/constant/allBlocks';
import { heicConversionService } from '@core/heic/service';
import { DesktopUploadCopyError } from '@core/mobile/nativeStagedUpload';
import { openFilePicker, openFolderPicker } from '@core/util/filePicker';
import { humanFileSize } from '@core/util/humanFileSize';
import {
  isNativeScopeDenialError,
  NativeRequestTooLargeError,
} from '@core/util/platformFetch';
import { holdAutomaticReload } from '@core/util/reloadForNewerBuild';
import { ThrownResultError } from '@core/util/result';
import {
  createStaticUploadFile,
  createUploadFile,
  isNativeStagedUpload,
  type UploadFile,
} from '@core/util/uploadFile';
import { Telemetry } from '@macro-inc/observability';
import {
  fileExtension,
  filenameWithoutExtension,
} from '@service-storage/util/filename';
import {
  DocumentNameTooLongError,
  type UploadFileOptions as DssUploadFileOptions,
  type UploadSuccess as DssUploadSuccessResult,
  upload as dssUpload,
} from '@service-storage/util/upload';

export { openFilePicker, openFolderPicker };

const MAX_FILE_BYTE_SIZE = 2 * 1000 * 1000 * 1000; // 2GB

type UploadDestination = 'dss' | 'static';

type StaticUploadSuccessResult = {
  name: string;
  id: string;
};

type Dss<T> = { destination: 'dss' } & T;

type Static<T> = { destination: 'static' } & T;

type Success<T> = { failed: false; pending: boolean } & T;

type Failure<T> = { failed: true } & T;

type UploadFailure = Failure<{ error: Error; name: string }>;

type DestinationUploadResult =
  | Dss<DssUploadSuccessResult>
  | Static<StaticUploadSuccessResult>;

type MaybeUploadResult = Success<DestinationUploadResult> | UploadFailure;

type DestinationRuleset<D extends UploadDestination = UploadDestination> =
  | D
  | ((file: UploadFile) => UploadDestination);

type ExtractDestination<T> = T extends UploadDestination
  ? T
  : UploadDestination;

type UploadFileResult<D extends UploadDestination> = D extends 'dss'
  ? Success<Dss<DssUploadSuccessResult>> | UploadFailure
  : D extends 'static'
    ? Success<Static<StaticUploadSuccessResult>> | UploadFailure
    : MaybeUploadResult;

type DssUploadFilesOptions = Omit<DssUploadFileOptions, 'unzipFolder'>;

/** regular file or a directory that was zipped */
type UploadFileEntry = {
  file: File;
  isFolder: boolean;
};

export type UploadInput = File | UploadFileEntry;

const getFileName = (file: { name: string }) =>
  filenameWithoutExtension(file.name) ?? file.name;

export const isFileUploadEntry = (file: UploadInput): file is UploadFileEntry =>
  'isFolder' in file;

const getDestination = (file: UploadFile, ruleset: DestinationRuleset) => {
  return ruleset instanceof Function ? ruleset(file) : ruleset;
};

const DEFAULT_DESTINATION_RULESET: DestinationRuleset = 'dss';

// Shared ruleset for chat input -> images/videos are static for inline display, everything else to DSS
export const chatRuleset: DestinationRuleset = (file: UploadFile) => {
  const fileType = blockAcceptedMimetypeToFileExtension[file.mimeType];
  const ext = fileExtension(file.name);

  // Images go to static for inline display
  if (
    file.mimeType.startsWith('image/') ||
    file.mimeType.startsWith('video/') ||
    blockAcceptsFileExtension('image', fileType) ||
    blockAcceptsFileExtension('video', fileType) ||
    (ext && blockAcceptsFileExtension('image', ext)) ||
    (ext && blockAcceptsFileExtension('video', ext))
  ) {
    return 'static';
  }

  return 'dss';
};

// Ruleset that forces an upload to dss.
export const forceDssRuleset: DestinationRuleset = (_: UploadFile) => 'dss';

class FileSizeExceededError extends Error {
  public limit: number;
  public fileName: string;
  private sizeString: string;

  constructor(fileName: string, limit = MAX_FILE_BYTE_SIZE) {
    const sizeString = humanFileSize(limit);
    const message = FileSizeExceededError.toString(sizeString, fileName);
    super(message);
    this.name = 'FileSizeExceededError';
    this.limit = limit;
    this.fileName = fileName;
    this.sizeString = sizeString;

    analytics.track('upload_error', {
      type: this.name,
    });
  }

  private static toString(sizeString: string, fileName: string) {
    return `File ${fileName} exceeds the size limit of ${sizeString}.`;
  }

  toString() {
    return FileSizeExceededError.toString(this.sizeString, this.fileName);
  }
}

class UnsupportedFileTypeError extends Error {
  public fileName: string;
  public fileType: string;

  constructor(fileName: string, fileType: string) {
    const message = `File type ${fileType} is not supported for ${fileName}`;
    super(message);
    this.name = 'UnsupportedFileTypeError';
    this.fileName = fileName;
    this.fileType = fileType;

    analytics.track('upload_error', {
      type: this.name,
    });
  }
}

export type { UploadErrorReason };

export type UploadErrorDetails = {
  reason: UploadErrorReason;
  httpStatus?: number;
};

function parseHttpStatus(message: string): number | undefined {
  const match = message.match(/\bstatus:\s*(\d{3})\b/i);
  if (!match) return undefined;
  const status = Number.parseInt(match[1], 10);
  return Number.isFinite(status) ? status : undefined;
}

function isAbortError(error: unknown): boolean {
  return (
    (error instanceof DOMException || error instanceof Error) &&
    error.name === 'AbortError'
  );
}

const RESULT_CODE_HTTP_STATUS: Record<string, number> = {
  UNAUTHORIZED: 401,
  FORBIDDEN: 403,
  NOT_FOUND: 404,
  CONFLICT: 409,
  GONE: 410,
};

function classifyResultError(
  first: ThrownResultError['errors'][number] | undefined
): UploadErrorDetails {
  if (!first) return { reason: 'unknown' };
  if (first.code === 'NETWORK_ERROR') return { reason: 'network' };
  if (first.code === 'DOCX_UPLOAD_JOB_FAILED') {
    return { reason: 'docx_job_failed' };
  }
  if (first.code === 'NATIVE_UPLOAD_FAILED') {
    return { reason: 'native_upload_failed' };
  }
  if (
    typeof first.status === 'number' &&
    Number.isFinite(first.status) &&
    first.status > 0
  ) {
    return { reason: 'http', httpStatus: first.status };
  }

  const mappedStatus = RESULT_CODE_HTTP_STATUS[first.code];
  if (mappedStatus != null) {
    return { reason: 'http', httpStatus: mappedStatus };
  }

  if (first.code === 'SERVER_ERROR') {
    return {
      reason: 'http',
      httpStatus: parseHttpStatus(first.message) ?? 500,
    };
  }
  if (first.code === 'HTTP_ERROR') {
    const parsed = parseHttpStatus(first.message);
    return parsed != null
      ? { reason: 'http', httpStatus: parsed }
      : { reason: 'http' };
  }
  return { reason: 'unknown' };
}

/**
 * Classifies an upload failure into a PII-free cause for analytics, logs, and
 * actionable user copy. Never inspects or returns file names, URLs, or payloads.
 */
export function classifyUploadError(error: unknown): UploadErrorDetails {
  if (error instanceof DocumentNameTooLongError) {
    return { reason: 'name_too_long' };
  }
  if (error instanceof NativeRequestTooLargeError) {
    return { reason: 'native_request_too_large' };
  }
  if (error instanceof DesktopUploadCopyError) {
    return { reason: 'desktop_copy_failed' };
  }
  if (isNativeScopeDenialError(error)) {
    return { reason: 'scope_denied' };
  }
  if (isAbortError(error)) {
    return { reason: 'aborted' };
  }
  if (error instanceof TypeError) {
    return { reason: 'network' };
  }
  if (error instanceof ThrownResultError) {
    return classifyResultError(error.errors[0]);
  }
  return { reason: 'unknown' };
}

function formatUploadFailureMessage(
  fileName: string,
  details: UploadErrorDetails,
  originalError?: Error | string
): string {
  if (originalError instanceof DocumentNameTooLongError) {
    return originalError.maxLength != null
      ? `Name too long (max ${originalError.maxLength} characters)`
      : 'Name too long';
  }
  if (
    originalError instanceof NativeRequestTooLargeError ||
    originalError instanceof DesktopUploadCopyError
  ) {
    return originalError.message;
  }

  switch (details.reason) {
    case 'scope_denied':
      return `Couldn't upload ${fileName} from this app version. Update Macro, or upload it from your browser.`;
    case 'network':
    case 'docx_job_failed':
      return `Couldn't upload ${fileName}. Check your connection and try again.`;
    case 'http':
      if (details.httpStatus === 401) {
        return `Couldn't upload ${fileName}. Sign in again and try again.`;
      }
      if (details.httpStatus === 413) {
        return `${fileName} is too large to upload.`;
      }
      if (details.httpStatus != null && details.httpStatus >= 500) {
        return `Couldn't upload ${fileName} due to a server error. Try again in a moment.`;
      }
      return `Couldn't upload ${fileName}. Please try again.`;
    case 'aborted':
      return `Upload cancelled: ${fileName}`;
    default:
      return `Couldn't upload ${fileName}. Please try again.`;
  }
}

class UploadError extends Error {
  public readonly originalError?: Error | string;
  public readonly details: UploadErrorDetails;

  constructor(
    file: { name: string },
    destination?: UploadDestination,
    originalError?: Error | string
  ) {
    const fileName = getFileName(file);
    const details = classifyUploadError(originalError);
    const message = formatUploadFailureMessage(
      fileName,
      details,
      originalError
    );
    super(message);

    this.originalError = originalError;
    this.details = details;
    this.name = 'UploadError';

    const statusFields =
      details.httpStatus != null ? { httpStatus: details.httpStatus } : {};

    console.error('upload failed', {
      destination,
      reason: details.reason,
      ...statusFields,
    });

    Telemetry.error('upload_error', {
      surface: 'upload',
      ...(destination ? { 'upload.destination': destination } : {}),
      'upload.reason': details.reason,
      ...(details.httpStatus != null
        ? { 'upload.http_status': details.httpStatus }
        : {}),
    });

    analytics.track('upload_error', {
      type: this.name,
      destination,
      reason: details.reason,
      ...statusFields,
    });
  }

  toString() {
    return this.message;
  }
}

function validateFileSize(file: UploadFile): void {
  if (file.size > MAX_FILE_BYTE_SIZE) {
    throw new FileSizeExceededError(getFileName(file));
  }
}

// Pre-upload processing for browser-backed files. Native staged uploads have
// already been encoded/staged by native code, and their JS `File` is only a
// placeholder, so browser-side conversions must not run on them.
async function processFile(file: UploadFile): Promise<UploadFile> {
  if (file.kind === 'browser' && heicConversionService.canConvert(file.file)) {
    return createUploadFile(await heicConversionService.convertFile(file.file));
  }
  return file;
}

async function uploadToDSS(
  file: UploadFile,
  options: DssUploadFileOptions
): Promise<DssUploadSuccessResult> {
  // Rust hashes desktop files; iOS staged media has no digest to give.
  if (
    isNativeStagedUpload(file) &&
    !file.sha256 &&
    file.source !== 'desktop-file'
  ) {
    throw new UploadError(
      file,
      'dss',
      'Native staged uploads require static upload'
    );
  }

  try {
    return await dssUpload(file.file, options);
  } catch (error) {
    throw new UploadError(
      file,
      'dss',
      error instanceof Error ? error : String(error)
    );
  }
}

async function uploadToStatic(
  file: UploadFile
): Promise<StaticUploadSuccessResult> {
  const name = getFileName(file);
  try {
    // `createStaticUploadFile` is the single static-file path for UploadFile:
    // browser files are PUT from JS; native staged files are PUT from Rust using
    // the staged token and the presigned URL requested inside that helper.
    const id = await createStaticUploadFile(file);
    return {
      name,
      id,
    };
  } catch (error) {
    throw new UploadError(
      file,
      'static',
      error instanceof Error ? error : String(error)
    );
  }
}

export function uploadFile<D extends UploadDestination = UploadDestination>(
  file: File,
  destinationRuleset: DestinationRuleset<D>,
  options?: DssUploadFileOptions
): Promise<UploadFileResult<ExtractDestination<D>>>;

export async function uploadFile(
  file: File,
  destinationRuleset: DestinationRuleset,
  dssOptions: DssUploadFileOptions = {}
): Promise<MaybeUploadResult> {
  const uploadSource = createUploadFile(file);
  // Reloading into a newer app build would cut the upload off.
  const releaseReloadHold = holdAutomaticReload();
  try {
    // A folder zip is held to the folder limits when it is made instead.
    if (!dssOptions.unzipFolder) validateFileSize(uploadSource);

    const processedFile = await processFile(uploadSource);

    const destination = destinationRuleset
      ? getDestination(processedFile, destinationRuleset)
      : getDestination(processedFile, DEFAULT_DESTINATION_RULESET);

    let result: DestinationUploadResult;
    let pending = false;
    if (destination === 'static') {
      const data = await uploadToStatic(processedFile);
      result = {
        destination: 'static',
        ...data,
      };
    } else {
      const data = await uploadToDSS(processedFile, dssOptions);
      result = {
        destination: 'dss',
        ...data,
      };
      if (data.type === 'folder') pending = true;
    }

    return { failed: false, pending, ...result };
  } catch (error) {
    const name = getFileName(uploadSource);
    return {
      failed: true,
      error:
        error instanceof Error
          ? error
          : new UploadError(uploadSource, undefined, String(error)),
      name,
    };
  } finally {
    releaseReloadHold();
  }
}

export function uploadFiles<D extends UploadDestination = UploadDestination>(
  fileList: UploadInput[],
  destinationRuleset: DestinationRuleset<D>,
  dssOptions?: DssUploadFilesOptions
): Promise<UploadFileResult<ExtractDestination<D>>[]>;

/** Supports both regular files and zipped folder uploads */
export async function uploadFiles(
  fileList: UploadInput[],
  destinationRuleset: DestinationRuleset,
  dssOptions: DssUploadFilesOptions = {}
): Promise<MaybeUploadResult[]> {
  if (fileList.length === 0) {
    return [];
  }

  const entries = fileList.map((file) =>
    isFileUploadEntry(file) ? file : { file, isFolder: false }
  );
  const files = entries.map((entry) => entry.file);

  // validate all files before uploading; folder zips met the folder limits
  for (const entry of entries) {
    if (entry.isFolder) continue;
    try {
      validateFileSize(createUploadFile(entry.file));
    } catch (error) {
      if (error instanceof FileSizeExceededError) {
        handleUploadError(error);
        throw error;
      }
    }
  }

  const uploadPromises = files.map((file, index) => {
    const isFolder = entries[index].isFolder;
    const uploadOptions: DssUploadFileOptions = isFolder
      ? {
          ...dssOptions,
          unzipFolder: true,
        }
      : dssOptions;
    return uploadFile(file, destinationRuleset, uploadOptions);
  });

  const results = await Promise.allSettled(uploadPromises);

  const uploadResults: MaybeUploadResult[] = results.map((result, index) => {
    if (result.status === 'fulfilled') {
      return result.value;
    } else {
      const file = files[index];
      const error = result.reason;
      let name = getFileName(file);
      return {
        failed: true,
        error: new UploadError(file, undefined, error),
        name,
      };
    }
  });

  const successfulUploads = uploadResults
    .filter((result) => !result.failed)
    .filter((result) => !result.pending);

  successfulUploads.forEach((result) => {
    toast.success(`Uploaded ${result.name}`);
  });

  const failedUploads = uploadResults.filter((result) => result.failed);

  failedUploads.forEach((result) => {
    handleUploadError(result.error);
  });

  return uploadResults;
}

function asNameTooLongError(error: Error): DocumentNameTooLongError | null {
  if (error instanceof DocumentNameTooLongError) return error;
  // The typed error can be wrapped by UploadError, which preserves the original.
  if (
    error instanceof UploadError &&
    error.originalError instanceof DocumentNameTooLongError
  ) {
    return error.originalError;
  }
  return null;
}

function handleUploadError(error: Error): void {
  if (!(error instanceof UploadError)) {
    console.error('Upload error:', error.name);
  }
  const nameTooLong = asNameTooLongError(error);
  if (nameTooLong != null) {
    const { maxLength } = nameTooLong;
    toast.failure(
      maxLength != null
        ? `Name too long (max ${maxLength} characters)`
        : 'Name too long'
    );
    return;
  }
  const original = error instanceof UploadError ? error.originalError : error;
  if (
    original instanceof NativeRequestTooLargeError ||
    original instanceof DesktopUploadCopyError
  ) {
    toast.failure(original.message);
    return;
  }
  if (
    error instanceof UploadError ||
    error instanceof FileSizeExceededError ||
    error instanceof UnsupportedFileTypeError ||
    error instanceof DirectoryFileCountExceededError ||
    error instanceof DirectoryFileSizeExceededError
  ) {
    toast.failure(error.toString());
  } else {
    toast.failure('Upload failed. Please try again.');
  }
}

function mapFileEntriesToFiles(
  entries: FileSystemFileEntry[]
): Promise<File>[] {
  if (entries.length === 0) {
    return [];
  }

  return entries.map(
    (entry) =>
      new Promise<File>((resolve, reject) => {
        entry.file(
          (file) => resolve(file),
          (error) => reject(error)
        );
      })
  );
}

export async function handleFileFolderDrop(
  fileEntries: FileSystemFileEntry[],
  folderEntries: FileSystemDirectoryEntry[],
  onFilesReady: (files: UploadFileEntry[]) => void | Promise<void>
): Promise<void> {
  const filesPromise = mapFileEntriesToFiles(fileEntries).map(
    async (filePromise) => {
      const file = await filePromise;
      if (!file) return;
      return {
        file,
        isFolder: false,
      };
    }
  );
  const zipFilesPromise = handleFoldersInput(folderEntries).map(
    async (filePromise) => {
      const file = await filePromise;
      if (!file) return;
      return {
        file,
        isFolder: true,
      };
    }
  );

  // Folders show in the upload indicator while they are zipped.
  const results = await Promise.allSettled([
    ...filesPromise,
    ...zipFilesPromise,
  ]);

  const uploadFiles: UploadFileEntry[] = [];
  for (const result of results) {
    if (result.status === 'fulfilled') {
      const entry = result.value;
      if (entry) {
        uploadFiles.push(entry);
      }
    } else if (result.status === 'rejected') {
      const error = result.reason;
      handleUploadError(
        error instanceof Error ? error : new Error('Failed to process')
      );
    }
  }

  await onFilesReady(uploadFiles);
}

export async function handleFolderSelect(
  files: File[],
  onFilesReady: (files: UploadFileEntry[]) => void | Promise<void>
): Promise<void> {
  const groups = groupPickedFolderFiles(files);

  const zipEntryPromises = Array.from(groups.entries()).map(
    ([folderName, group]) =>
      zipFiles(folderName, group.files, group.details).then((zip) => ({
        file: zip,
        isFolder: true,
      }))
  );

  // Folders show in the upload indicator while they are zipped.
  const results = await Promise.allSettled(zipEntryPromises);

  const uploadFiles: UploadFileEntry[] = [];
  for (const result of results) {
    if (result.status === 'fulfilled') {
      const entry = result.value;
      if (entry) {
        uploadFiles.push(entry);
      }
    } else if (result.status === 'rejected') {
      const error = result.reason;
      handleUploadError(
        error instanceof Error ? error : new Error('Failed to process')
      );
    }
  }

  await onFilesReady(uploadFiles);
}
