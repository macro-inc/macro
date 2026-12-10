import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  createDocument: vi.fn(),
  deleteDocument: vi.fn(),
  browserPut: vi.fn(),
  ready: vi.fn(),
  createUploadZipRequest: vi.fn(),
  waitForFolderUpload: vi.fn(),
  folderZipSha256: vi.fn(),
  toastSuccess: vi.fn(),
  toastFailure: vi.fn(),
  toastAlert: vi.fn(),
  trackUpload: vi.fn(),
  uploadPreparing: vi.fn(),
  uploadSending: vi.fn(),
  uploadProcessing: vi.fn(),
  uploadDone: vi.fn(),
  contentHash: vi.fn(),
  hashFile: vi.fn(),
  fetch: vi.fn(),
  userInfo: vi.fn(),
  refetchSoupEntity: vi.fn(),
  refreshActiveGraphqlFoldersQueries: vi.fn(),
}));
vi.mock('@tauri-apps/api/core', () => ({
  invoke: mocks.invoke,
  convertFileSrc: (path: string) => path,
  Channel: class {},
}));
vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: {
    success: mocks.toastSuccess,
    failure: mocks.toastFailure,
    alert: mocks.toastAlert,
  },
}));
vi.mock('@core/client/zipWorkerClient', () => ({
  getFolderZipSha256: mocks.folderZipSha256,
}));
vi.mock('@core/component/UploadProgress/uploadProgress', () => ({
  trackUpload: mocks.trackUpload,
}));
vi.mock('@core/constant/allBlocks', () => ({
  blockAcceptedMimetypeToFileExtension: { 'application/pdf': 'pdf' },
}));
vi.mock('@core/constant/PaywallState', () => ({
  usePaywallState: () => ({ showPaywall: vi.fn() }),
  PaywallKey: {},
}));
vi.mock('@core/util/hash', () => ({ contentHash: mocks.contentHash }));
vi.mock('@core/util/hashFile', () => ({ hashFile: mocks.hashFile }));
vi.mock('@queries/client', () => ({
  queryClient: { getQueryData: mocks.userInfo },
}));
vi.mock('@queries/storage/document-location', () => ({
  waitForDocumentContentReady: mocks.ready,
}));
vi.mock('@queries/soup/cache', () => ({
  refetchSoupEntity: mocks.refetchSoupEntity,
}));
vi.mock('@queries/storage/graphql-folders', () => ({
  refreshActiveGraphqlFoldersQueries: mocks.refreshActiveGraphqlFoldersQueries,
}));
vi.mock('./folderUploadStatus', () => ({
  waitForFolderUpload: mocks.waitForFolderUpload,
}));
vi.mock('@service-storage/client', () => ({
  DOCUMENT_NAME_TOO_LONG_CODE: 'name-too-long',
  storageServiceClient: {
    createDocument: mocks.createDocument,
    deleteDocument: mocks.deleteDocument,
    projects: { createUploadZipRequest: mocks.createUploadZipRequest },
  },
}));
vi.mock('@service-storage/util/uploadToPresignedUrl', () => ({
  uploadToPresignedUrl: mocks.browserPut,
}));
vi.mock('@service-storage/websocket', () => ({ storageWS: {} }));
vi.mock('./uploadDocx', () => ({ uploadDocx: vi.fn() }));

import { createNativeStagedUploadFile } from '@core/mobile/nativeStagedUpload';
import { ThrownResultError } from '@core/util/result';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import {
  readPendingFolderUploads,
  rememberPendingFolderUpload,
} from './pendingFolderUploads';
import { resumePendingFolderUploads, upload } from './upload';

const USER_ID = 'macro|user@example.com';

function stagedPdf() {
  const file = createNativeStagedUploadFile('share', {
    token: 'share-stage-test',
    name: 'manual.pdf',
    mimeType: 'application/pdf',
    size: 400_000_000,
    previewPath: null,
    sha256: 'ab'.repeat(32),
  })!;
  Object.defineProperty(file, 'arrayBuffer', {
    value: () => {
      throw new Error('Must not read the empty JS placeholder');
    },
  });
  return file;
}
beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
  mocks.userInfo.mockReturnValue({ id: USER_ID });
  mocks.invoke.mockResolvedValue(undefined);
  vi.stubGlobal('fetch', mocks.fetch);
  mocks.contentHash.mockResolvedValue('cd'.repeat(32));
  mocks.hashFile.mockResolvedValue('cd'.repeat(32));
  mocks.trackUpload.mockReturnValue({
    preparing: mocks.uploadPreparing,
    sending: mocks.uploadSending,
    processing: mocks.uploadProcessing,
    done: mocks.uploadDone,
  });
  mocks.browserPut.mockResolvedValue(ok(undefined));
  mocks.createUploadZipRequest.mockResolvedValue(
    ok({ presignedUrl: 'https://example.com/zip', requestId: 'zip-request' })
  );
  mocks.waitForFolderUpload.mockResolvedValue({
    status: 'completed',
    projectId: 'project',
  });
  mocks.createDocument.mockResolvedValue(
    ok({
      metadata: { documentId: 'doc', documentVersionId: 1 },
      presignedUrl: 'https://example.com/upload',
      contentType: 'application/pdf',
      fileType: 'pdf',
    })
  );
  mocks.ready.mockResolvedValue({ content: { state: 'ready' } });
  mocks.refreshActiveGraphqlFoldersQueries.mockResolvedValue(undefined);
});
afterEach(() => vi.unstubAllGlobals());
describe('native shared document upload', () => {
  it('uses the staged checksum and streams native bytes without reading the JS placeholder', async () => {
    const result = await upload(stagedPdf(), { hideProgressIndicator: true });
    expect(result).toMatchObject({ type: 'document', documentId: 'doc' });
    expect(mocks.createDocument).toHaveBeenCalledWith(
      expect.objectContaining({
        sha: 'ab'.repeat(32),
        documentName: 'manual.pdf',
      })
    );
    expect(mocks.invoke).toHaveBeenCalledWith(
      'upload_staged_file_to_presigned_url',
      expect.objectContaining({
        source: 'share',
        token: 'share-stage-test',
        uploadUrl: 'https://example.com/upload',
        mimeType: 'application/pdf',
        checksumSha256: btoa(
          String.fromCharCode(...new Uint8Array(32).fill(171))
        ),
      })
    );
    expect(mocks.browserPut).not.toHaveBeenCalled();
    expect(mocks.deleteDocument).not.toHaveBeenCalled();
    expect(mocks.fetch).not.toHaveBeenCalled();
    expect(mocks.contentHash).not.toHaveBeenCalled();
  });
  it('removes the newly created document if the native PUT fails', async () => {
    mocks.invoke.mockRejectedValue(new Error('Upload failed'));
    await expect(
      upload(stagedPdf(), { hideProgressIndicator: true })
    ).rejects.toThrow('Failed to upload file');
    expect(mocks.deleteDocument).toHaveBeenCalledWith({ documentId: 'doc' });
    expect(mocks.ready).not.toHaveBeenCalled();
  });
});

describe('pdf upload checksums', () => {
  function stagedWithoutChecksum() {
    const file = createNativeStagedUploadFile('pasteboard', {
      token: 'ios-stage-test',
      name: 'attachment.pdf',
      mimeType: 'application/pdf',
      size: 3,
      previewPath: 'https://asset.localhost/attachment',
    })!;
    Object.defineProperty(file, 'arrayBuffer', {
      value: () => {
        throw new Error('Must not read the empty JS placeholder');
      },
    });
    return file;
  }

  it('hashes staged bytes when the native source provides no checksum', async () => {
    const bytes = new Uint8Array([1, 2, 3]).buffer;
    mocks.fetch.mockResolvedValue({
      ok: true,
      arrayBuffer: async () => bytes,
    });

    await upload(stagedWithoutChecksum());

    expect(mocks.fetch).toHaveBeenCalledWith(
      'https://asset.localhost/attachment'
    );
    expect(mocks.contentHash).toHaveBeenCalledWith(bytes);
    expect(mocks.createDocument).toHaveBeenCalledWith(
      expect.objectContaining({ sha: 'cd'.repeat(32) })
    );
    expect(mocks.invoke).toHaveBeenCalledWith(
      'upload_staged_file_to_presigned_url',
      expect.objectContaining({
        token: 'ios-stage-test',
        checksumSha256: btoa(
          String.fromCharCode(...new Uint8Array(32).fill(205))
        ),
      })
    );
    expect(mocks.browserPut).not.toHaveBeenCalled();
  });

  it('clears the progress indicator and creates no upload request if staged checksum calculation fails', async () => {
    mocks.fetch.mockRejectedValue(new Error('Native bytes unavailable'));

    await expect(upload(stagedWithoutChecksum())).rejects.toThrow(
      'Native bytes unavailable'
    );

    expect(mocks.uploadDone).toHaveBeenCalledOnce();
    expect(mocks.createDocument).not.toHaveBeenCalled();
    expect(mocks.createUploadZipRequest).not.toHaveBeenCalled();
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(mocks.browserPut).not.toHaveBeenCalled();
  });
});

describe('browser upload checksums', () => {
  // A large file read whole is held in memory several times over; the upload
  // must hash it with `hashFile` and send the file itself.
  function unreadableFile(name: string, type: string) {
    const file = new File([], name, { type });
    Object.defineProperty(file, 'arrayBuffer', {
      value: () => {
        throw new Error('Must not read the whole file into memory');
      },
    });
    return file;
  }

  it('hashes the file and sends the file itself as the body', async () => {
    const file = unreadableFile('browser.pdf', 'application/pdf');

    await upload(file);

    expect(mocks.hashFile).toHaveBeenCalledWith(file, mocks.uploadPreparing);
    expect(mocks.browserPut).toHaveBeenCalledWith({
      presignedUrl: 'https://example.com/upload',
      buffer: file,
      sha: 'cd'.repeat(32),
      type: 'application/pdf',
      onProgress: mocks.uploadSending,
    });
    expect(mocks.fetch).not.toHaveBeenCalled();
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(mocks.trackUpload).toHaveBeenCalledWith('browser', 0);
    expect(mocks.uploadProcessing).toHaveBeenCalledOnce();
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
  });

  it('deletes the created document and clears progress if the PUT throws', async () => {
    const file = unreadableFile('browser.pdf', 'application/pdf');
    mocks.browserPut.mockRejectedValue(new TypeError('Failed to fetch'));

    await expect(upload(file)).rejects.toThrow('Failed to fetch');

    expect(mocks.deleteDocument).toHaveBeenCalledWith({ documentId: 'doc' });
    expect(mocks.uploadProcessing).not.toHaveBeenCalled();
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
  });

  it('keeps the original PUT failure when cleanup deletion also fails', async () => {
    const file = unreadableFile('browser.pdf', 'application/pdf');
    mocks.browserPut.mockRejectedValue(new TypeError('Failed to fetch'));
    mocks.deleteDocument.mockRejectedValue(new Error('Offline'));

    await expect(upload(file)).rejects.toThrow('Failed to fetch');

    expect(mocks.deleteDocument).toHaveBeenCalledWith({ documentId: 'doc' });
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
  });

  it('deletes the created document and preserves the HTTP status when storage rejects the PUT', async () => {
    const file = unreadableFile('browser.pdf', 'application/pdf');
    mocks.browserPut.mockResolvedValue(
      err([{ code: 'SERVER_ERROR', message: 'Upload failed', status: 503 }])
    );

    const failure = await upload(file).catch((error) => error);

    expect(failure).toBeInstanceOf(ThrownResultError);
    expect((failure as ThrownResultError).errors).toEqual([
      { code: 'SERVER_ERROR', message: 'Upload failed', status: 503 },
    ]);
    expect(mocks.deleteDocument).toHaveBeenCalledWith({ documentId: 'doc' });
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
  });

  it('clears the progress indicator before creating a document if hashing fails', async () => {
    const file = unreadableFile('browser.pdf', 'application/pdf');
    mocks.hashFile.mockRejectedValue(new Error('Hash failed'));

    await expect(upload(file)).rejects.toThrow('Hash failed');

    expect(mocks.uploadDone).toHaveBeenCalledOnce();
    expect(mocks.createDocument).not.toHaveBeenCalled();
    expect(mocks.browserPut).not.toHaveBeenCalled();
  });
});

describe('folder uploads', () => {
  function folderZip() {
    const file = new File(['zip bytes'], 'Archive.zip', {
      type: 'application/zip',
    });
    Object.defineProperty(file, 'arrayBuffer', {
      value: () => {
        throw new Error('Must not read a folder zip into memory');
      },
    });
    return file;
  }

  it('sends the zip itself with the hash it was written with', async () => {
    const file = folderZip();
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));

    const result = await upload(file, { unzipFolder: true });

    expect(result.type).toBe('folder');
    expect(mocks.createUploadZipRequest).toHaveBeenCalledWith({
      sha: 'ef'.repeat(32),
      name: 'Archive',
      parentId: undefined,
    });
    expect(mocks.browserPut).toHaveBeenCalledWith({
      presignedUrl: 'https://example.com/zip',
      buffer: file,
      sha: 'ef'.repeat(32),
      type: 'application/zip',
      onProgress: mocks.uploadSending,
    });
    expect(mocks.contentHash).not.toHaveBeenCalled();
  });

  it('keeps the progress indicator until the server finishes the folder', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    let finish!: (outcome: unknown) => void;
    mocks.waitForFolderUpload.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );

    const result = await upload(folderZip(), { unzipFolder: true });

    expect(mocks.uploadProcessing).toHaveBeenCalledWith(null);
    expect(mocks.uploadDone).not.toHaveBeenCalled();
    finish({ status: 'completed', projectId: 'project' });
    await vi.waitFor(() => expect(mocks.uploadDone).toHaveBeenCalledOnce());
    if (result.type !== 'folder') throw new Error('expected a folder');
    await expect(result.projectId).resolves.toBe('project');
    expect(mocks.toastSuccess).toHaveBeenCalledWith('Uploaded Archive');
  });

  it('says it could not confirm a folder rather than that it failed', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    mocks.waitForFolderUpload.mockResolvedValue({ status: 'unknown' });

    const result = await upload(folderZip(), { unzipFolder: true });

    if (result.type !== 'folder') throw new Error('expected a folder');
    await expect(result.projectId).resolves.toBeUndefined();
    expect(mocks.toastFailure).not.toHaveBeenCalled();
    expect(mocks.toastAlert).toHaveBeenCalledWith(
      "Couldn't confirm that Archive finished uploading. Check Drive in a few minutes."
    );
  });

  it('counts the files a partial upload left behind', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    mocks.waitForFolderUpload.mockResolvedValue({
      status: 'partially_completed',
      projectId: 'project',
      progress: { filesTotal: 814, filesStored: 811, filesFailed: 3 },
    });

    const result = await upload(folderZip(), { unzipFolder: true });

    if (result.type !== 'folder') throw new Error('expected a folder');
    await expect(result.projectId).resolves.toBe('project');
    expect(mocks.toastAlert).toHaveBeenCalledWith(
      'Uploaded Archive, but 3 of 814 files could not be uploaded'
    );
  });

  it('remembers a sent folder until its outcome is shown', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    let finish!: (outcome: unknown) => void;
    mocks.waitForFolderUpload.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );

    const result = await upload(folderZip(), { unzipFolder: true });

    expect(readPendingFolderUploads(USER_ID)).toEqual([
      expect.objectContaining({ requestId: 'zip-request', name: 'Archive' }),
    ]);
    finish({ status: 'failed' });
    if (result.type !== 'folder') throw new Error('expected a folder');
    await result.projectId;
    expect(readPendingFolderUploads(USER_ID)).toEqual([]);
  });

  it('does not remember a folder when no one is signed in', async () => {
    mocks.userInfo.mockReturnValue(undefined);
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));

    const result = await upload(folderZip(), { unzipFolder: true });

    expect(localStorage.length).toBe(0);
    if (result.type !== 'folder') throw new Error('expected a folder');
    await expect(result.projectId).resolves.toBe('project');
  });

  it('shows a folder sent before the page loaded until the server finishes it', async () => {
    const sentAt = Date.now() - 60_000;
    rememberPendingFolderUpload(USER_ID, {
      requestId: 'earlier-request',
      name: 'Records',
      sentAt,
    });
    mocks.waitForFolderUpload.mockResolvedValue({
      status: 'partially_completed',
      projectId: 'project',
      progress: { filesTotal: 10, filesStored: 9, filesFailed: 1 },
    });

    await Promise.all(resumePendingFolderUploads(USER_ID));

    expect(mocks.trackUpload).toHaveBeenCalledWith('Records', 0);
    expect(mocks.uploadProcessing).toHaveBeenCalledWith(null);
    expect(mocks.waitForFolderUpload).toHaveBeenCalledWith(
      'earlier-request',
      expect.any(Function),
      { sentAt }
    );
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
    expect(mocks.toastAlert).toHaveBeenCalledWith(
      'Uploaded Records, but 1 of 10 files could not be uploaded'
    );
    expect(readPendingFolderUploads(USER_ID)).toEqual([]);
  });

  it('does not promise a resumed folder will show up soon', async () => {
    rememberPendingFolderUpload(USER_ID, {
      requestId: 'unconfirmed-request',
      name: 'Records',
      sentAt: Date.now(),
    });
    mocks.waitForFolderUpload.mockResolvedValue({ status: 'unknown' });

    await Promise.all(resumePendingFolderUploads(USER_ID));

    expect(mocks.toastAlert).toHaveBeenCalledWith(
      "Couldn't confirm that Records finished uploading. Check Drive."
    );
    expect(readPendingFolderUploads(USER_ID)).toEqual([]);
  });

  it('follows a folder once in the tab that sent it', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    mocks.createUploadZipRequest.mockResolvedValue(
      ok({ presignedUrl: 'https://example.com/zip', requestId: 'sent-here' })
    );
    let finish!: (outcome: unknown) => void;
    mocks.waitForFolderUpload.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );

    const result = await upload(folderZip(), { unzipFolder: true });

    expect(resumePendingFolderUploads(USER_ID)).toEqual([]);
    expect(mocks.waitForFolderUpload).toHaveBeenCalledOnce();
    finish({ status: 'completed', projectId: 'project' });
    if (result.type !== 'folder') throw new Error('expected a folder');
    await result.projectId;
  });

  it('shows how a folder ended once even if another tab writes its record back', async () => {
    const record = {
      requestId: 'settled-request',
      name: 'Records',
      sentAt: Date.now(),
    };
    rememberPendingFolderUpload(USER_ID, record);
    mocks.waitForFolderUpload.mockResolvedValue({
      status: 'completed',
      projectId: 'project',
    });
    await Promise.all(resumePendingFolderUploads(USER_ID));

    rememberPendingFolderUpload(USER_ID, record);

    expect(resumePendingFolderUploads(USER_ID)).toEqual([]);
    expect(mocks.waitForFolderUpload).toHaveBeenCalledOnce();
  });

  it('refuses a zip the app did not prepare before asking for an upload URL', async () => {
    mocks.folderZipSha256.mockReturnValue(undefined);

    await expect(upload(folderZip(), { unzipFolder: true })).rejects.toThrow(
      'Folder was not prepared for upload'
    );

    expect(mocks.createUploadZipRequest).not.toHaveBeenCalled();
    expect(mocks.uploadDone).toHaveBeenCalledOnce();
  });
});

describe('Soup list refresh after upload', () => {
  it('refreshes Soup lists after a document upload finishes', async () => {
    const file = new File(['sheet'], 'report.xlsx', {
      type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    });

    await upload(file);

    expect(mocks.refetchSoupEntity).toHaveBeenCalledWith('doc', 'document', {
      ownTouch: true,
      refreshGraphql: true,
    });
  });

  it('does not refresh Soup lists when a document upload fails', async () => {
    mocks.browserPut.mockRejectedValue(new TypeError('Failed to fetch'));
    const file = new File(['sheet'], 'report.xlsx', {
      type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    });

    await expect(upload(file)).rejects.toThrow('Failed to fetch');

    expect(mocks.refetchSoupEntity).not.toHaveBeenCalled();
  });

  it('skips Soup refresh when the cache session changes during a document upload', async () => {
    let resolveReady!: (value: { content: { state: string } }) => void;
    mocks.ready.mockReturnValue(
      new Promise((resolve) => {
        resolveReady = resolve;
      })
    );
    const file = new File(['sheet'], 'report.xlsx', {
      type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    });

    const pending = upload(file);
    await vi.waitFor(() => expect(mocks.ready).toHaveBeenCalledOnce());
    await cacheSessionGeneration.transition(async () => {});
    resolveReady({ content: { state: 'ready' } });
    await pending;

    expect(mocks.refetchSoupEntity).not.toHaveBeenCalled();
  });

  it('refreshes Soup and folder lists when a folder upload completes or partially completes', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    mocks.createUploadZipRequest.mockResolvedValueOnce(
      ok({ presignedUrl: 'https://example.com/zip', requestId: 'zip-complete' })
    );
    mocks.waitForFolderUpload.mockResolvedValueOnce({
      status: 'completed',
      projectId: 'project-1',
    });

    const completed = await upload(
      new File(['zip'], 'Archive.zip', { type: 'application/zip' }),
      { unzipFolder: true }
    );
    if (completed.type !== 'folder') throw new Error('expected a folder');
    await completed.projectId;

    expect(mocks.refetchSoupEntity).toHaveBeenCalledWith(
      'project-1',
      'project',
      { ownTouch: true, refreshGraphql: true }
    );
    expect(mocks.refreshActiveGraphqlFoldersQueries).toHaveBeenCalledTimes(1);

    mocks.createUploadZipRequest.mockResolvedValueOnce(
      ok({ presignedUrl: 'https://example.com/zip', requestId: 'zip-partial' })
    );
    mocks.waitForFolderUpload.mockResolvedValueOnce({
      status: 'partially_completed',
      projectId: 'project-partial',
      progress: { filesTotal: 5, filesStored: 4, filesFailed: 1 },
    });

    const partial = await upload(
      new File(['zip'], 'Partial.zip', { type: 'application/zip' }),
      { unzipFolder: true }
    );
    if (partial.type !== 'folder') throw new Error('expected a folder');
    await partial.projectId;

    expect(mocks.refetchSoupEntity).toHaveBeenCalledWith(
      'project-partial',
      'project',
      { ownTouch: true, refreshGraphql: true }
    );
    expect(mocks.refreshActiveGraphqlFoldersQueries).toHaveBeenCalledTimes(2);
  });

  it('skips Soup and folder refreshes when a folder upload fails, is unknown, or the session changes', async () => {
    mocks.folderZipSha256.mockReturnValue('ef'.repeat(32));
    mocks.createUploadZipRequest.mockResolvedValueOnce(
      ok({ presignedUrl: 'https://example.com/zip', requestId: 'zip-failed' })
    );
    mocks.waitForFolderUpload.mockResolvedValueOnce({ status: 'failed' });

    const failed = await upload(
      new File(['zip'], 'Failed.zip', { type: 'application/zip' }),
      { unzipFolder: true }
    );
    if (failed.type !== 'folder') throw new Error('expected a folder');
    await failed.projectId;

    mocks.createUploadZipRequest.mockResolvedValueOnce(
      ok({ presignedUrl: 'https://example.com/zip', requestId: 'zip-unknown' })
    );
    mocks.waitForFolderUpload.mockResolvedValueOnce({ status: 'unknown' });

    const unknown = await upload(
      new File(['zip'], 'Unknown.zip', { type: 'application/zip' }),
      { unzipFolder: true }
    );
    if (unknown.type !== 'folder') throw new Error('expected a folder');
    await unknown.projectId;
    expect(mocks.refetchSoupEntity).not.toHaveBeenCalled();
    expect(mocks.refreshActiveGraphqlFoldersQueries).not.toHaveBeenCalled();

    let finishPut!: (value: ReturnType<typeof ok<undefined>>) => void;
    mocks.createUploadZipRequest.mockResolvedValueOnce(
      ok({
        presignedUrl: 'https://example.com/zip',
        requestId: 'zip-retired-put',
      })
    );
    mocks.browserPut.mockReturnValueOnce(
      new Promise((resolve) => {
        finishPut = resolve;
      })
    );
    mocks.waitForFolderUpload.mockResolvedValueOnce({
      status: 'completed',
      projectId: 'project-retired-put',
    });

    const retiredDuringPut = upload(
      new File(['zip'], 'RetiredPut.zip', { type: 'application/zip' }),
      { unzipFolder: true }
    );
    await vi.waitFor(() => expect(mocks.browserPut).toHaveBeenCalledTimes(3));
    await cacheSessionGeneration.transition(async () => {});
    finishPut(ok(undefined));
    const retiredResult = await retiredDuringPut;
    if (retiredResult.type !== 'folder') throw new Error('expected a folder');
    await retiredResult.projectId;

    expect(mocks.refetchSoupEntity).not.toHaveBeenCalled();
    expect(mocks.refreshActiveGraphqlFoldersQueries).not.toHaveBeenCalled();
  });
});
