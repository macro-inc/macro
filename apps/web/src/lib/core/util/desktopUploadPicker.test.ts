import { beforeEach, expect, it, vi } from 'vitest';

const native = vi.hoisted(() => ({
  tauri: true,
  desktop: true,
  invoke: vi.fn<(command: string, args?: unknown) => Promise<unknown>>(),
}));
const telemetryError = vi.hoisted(() => vi.fn());
const webviewFetch = vi.hoisted(() => vi.fn<typeof fetch>());

vi.mock('@tauri-apps/api/core', () => ({
  invoke: native.invoke,
  convertFileSrc: (path: string) => `asset://${path}`,
  Channel: class {},
}));
vi.mock('@core/util/platform', () => ({
  isTauri: () => native.tauri,
  isDesktopPlatform: () => native.desktop,
}));
vi.mock('@core/util/platformFetch', () => ({ webviewFetch }));
vi.mock('@core/util/hashFile', () => ({ hashFile: vi.fn() }));
vi.mock('@core/util/hash', () => ({ contentHash: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error: telemetryError, warn: vi.fn() },
}));

/** Loads the module afresh, so it asks the native build for support again. */
async function loadPicker(support: () => Promise<unknown>) {
  vi.resetModules();
  native.invoke.mockReset();
  native.invoke.mockImplementation((command) =>
    command === 'desktop_upload_support' ? support() : Promise.resolve([])
  );
  const picker = await import('./desktopUploadPicker');
  // Let the support probe settle.
  await new Promise((resolve) => setTimeout(resolve));
  return picker;
}

beforeEach(() => {
  native.tauri = true;
  native.desktop = true;
  telemetryError.mockClear();
  webviewFetch.mockReset();
  vi.restoreAllMocks();
});

it('opens the file input within the click without a native picker', async () => {
  const { pickUploadFilesOrOpenInput } = await loadPicker(() =>
    Promise.reject(new Error('Command desktop_upload_support not found'))
  );
  const openFileInput = vi.fn();

  const picking = pickUploadFilesOrOpenInput(openFileInput);

  expect(openFileInput).toHaveBeenCalledOnce();
  await expect(picking).resolves.toEqual([]);
  expect(native.invoke).not.toHaveBeenCalledWith(
    'pick_desktop_upload_files',
    expect.anything()
  );
});

it('opens the file input on the web', async () => {
  native.tauri = false;
  native.desktop = false;
  const { pickUploadFilesOrOpenInput } = await loadPicker(async () => ({
    picker: true,
  }));
  const openFileInput = vi.fn();

  await expect(pickUploadFilesOrOpenInput(openFileInput)).resolves.toEqual([]);
  expect(openFileInput).toHaveBeenCalledOnce();
  expect(native.invoke).not.toHaveBeenCalled();
});

it('returns native picks as staged placeholder files', async () => {
  const { pickUploadFilesOrOpenInput } = await loadPicker(async () => ({
    picker: true,
  }));
  native.invoke.mockImplementation(async (command) =>
    command === 'pick_desktop_upload_files'
      ? [
          {
            token: 'desktop-file-0123',
            name: 'clip.mp4',
            mimeType: 'video/mp4',
            size: 200_000_000,
            lastModified: 1_700_000_000,
            previewPath: '/Users/someone/clip.mp4',
          },
        ]
      : undefined
  );
  const openFileInput = vi.fn();

  const files = await pickUploadFilesOrOpenInput(openFileInput, {
    multiple: true,
    accept: ['video/*', '.mov'],
  });

  expect(openFileInput).not.toHaveBeenCalled();
  expect(native.invoke).toHaveBeenCalledWith('pick_desktop_upload_files', {
    multiple: true,
    accept: ['video/*', '.mov'],
  });
  expect(files).toHaveLength(1);
  expect(files[0]).toMatchObject({ name: 'clip.mp4', type: 'video/mp4' });
  // The module instance the picker tagged with, after `resetModules`.
  const { getNativeStagedUpload } = await import(
    '@core/mobile/nativeStagedUpload'
  );
  expect(getNativeStagedUpload(files[0])).toMatchObject({
    source: 'desktop-file',
    token: 'desktop-file-0123',
    size: 200_000_000,
    previewSrc: 'asset:///Users/someone/clip.mp4',
  });
});

it('falls back to the file input when the native picker fails', async () => {
  const { pickUploadFilesOrOpenInput } = await loadPicker(async () => ({
    picker: true,
  }));
  native.invoke.mockRejectedValue(new Error('dialog failed'));
  const openFileInput = vi.fn();

  await expect(pickUploadFilesOrOpenInput(openFileInput)).resolves.toEqual([]);
  expect(openFileInput).toHaveBeenCalledOnce();
  expect(telemetryError).toHaveBeenCalledOnce();
});

it('splits an accept attribute into its entries', async () => {
  const { acceptList } = await loadPicker(async () => ({ picker: false }));
  expect(acceptList(' image/*, video/*,,.mov ')).toEqual([
    'image/*',
    'video/*',
    '.mov',
  ]);
  expect(acceptList(undefined)).toEqual([]);
});

it('reads a small picked file into a real File', async () => {
  const { pickUploadFilesOrOpenInput } = await loadPicker(async () => ({
    picker: true,
  }));
  native.invoke.mockImplementation(async (command) =>
    command === 'pick_desktop_upload_files'
      ? [
          {
            token: 'desktop-file-0123',
            name: 'photo.heic',
            mimeType: 'image/heic',
            size: 5,
            lastModified: 1_700_000_000,
            previewPath: '/Users/someone/photo.heic',
          },
        ]
      : undefined
  );
  // jsdom's File can't read a Blob from Node's Response, so hand it its own.
  webviewFetch.mockResolvedValue({
    ok: true,
    blob: async () => new Blob(['bytes']),
  } as Response);

  const [file] = await pickUploadFilesOrOpenInput(vi.fn());

  expect(webviewFetch).toHaveBeenCalledWith(
    'asset:///Users/someone/photo.heic'
  );
  expect([file.name, file.type, file.size, file.lastModified]).toEqual([
    'photo.heic',
    'image/heic',
    5,
    1_700_000_000,
  ]);
  const { getNativeStagedUpload } = await import(
    '@core/mobile/nativeStagedUpload'
  );
  expect(getNativeStagedUpload(file)).toBeUndefined();
});

it('keeps the selection lost to a late native failure out of the file input', async () => {
  const { pickUploadFilesOrOpenInput } = await loadPicker(async () => ({
    picker: true,
  }));
  let now = 0;
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  native.invoke.mockImplementation(async () => {
    now = 30_000;
    throw new Error('dialog failed');
  });
  const openFileInput = vi.fn();

  await expect(pickUploadFilesOrOpenInput(openFileInput)).resolves.toEqual([]);
  expect(openFileInput).not.toHaveBeenCalled();
  expect(telemetryError).toHaveBeenCalledOnce();
});
