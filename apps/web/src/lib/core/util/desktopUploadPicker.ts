import { invoke } from '@app/lib/tauri/invoke';
import {
  createNativeStagedUploadFile,
  NATIVE_UPLOAD_MIN_BYTES,
  type NativeStagedUploadData,
} from '@core/mobile/nativeStagedUpload';
import { fireAndForget } from '@core/util/fireAndForget';
import { isDesktopPlatform, isTauri } from '@core/util/platform';
import { webviewFetch } from '@core/util/platformFetch';
import { Telemetry } from '@macro-inc/observability';
import { convertFileSrc } from '@tauri-apps/api/core';
import { ResultAsync } from 'neverthrow';

/**
 * The desktop app's own file picker for uploads.
 *
 * A file chosen in the page's file input can only be read into the page, and
 * uploading it from there copies every byte into the renderer and across IPC.
 * The native picker gives Rust the file's path instead: each pick comes back
 * as a placeholder `File` (`createNativeStagedUploadFile`, as iOS photo picks
 * do) that uploads from disk and previews through the asset protocol. A
 * small file is read into a real `File` instead, so it takes the browser
 * path as before (HEIC conversion, blob previews). Only pickers whose files
 * go through the upload pipeline use it; a picker whose caller reads the
 * file's bytes keeps the file input.
 */

/**
 * A native failure this soon after the click still leaves the click's user
 * activation, which the file input needs to open. A later one followed the
 * user working the dialog.
 */
const INPUT_FALLBACK_WINDOW_MS = 1000;

type DesktopUploadSupport = { picker: boolean };

type PickOptions = {
  multiple?: boolean;
  /** The page's accept list: MIME types, `type/*` or `.ext`. */
  accept?: string[];
};

/**
 * Whether this native build has the picker, known before any click: the
 * picker must open inside the click, so the answer can't wait for IPC. Until
 * it arrives, and on builds without the command, the file input opens.
 */
let pickerAvailable = false;

async function loadPickerSupport() {
  if (!isTauri() || !isDesktopPlatform()) return;
  // Fails with `Command … not found` on native builds before the picker.
  const support = await ResultAsync.fromPromise(
    invoke<DesktopUploadSupport>('desktop_upload_support'),
    (error) => error
  );
  pickerAvailable = support.isOk() && support.value.picker;
}
/** Settles once the startup probe has answered; it never rejects. */
export const pickerSupportLoaded = loadPickerSupport();
fireAndForget(pickerSupportLoaded, 'desktop-upload-picker');

/** The accept list of a file input's `accept` attribute. */
export function acceptList(accept: string | undefined): string[] {
  return (accept ?? '')
    .split(',')
    .map((entry) => entry.trim())
    .filter(Boolean);
}

/**
 * Opens the native picker. Resolves to the picked files (empty when the user
 * cancels), or null when there is no native picker or it failed, so the
 * caller opens its file input instead.
 */
async function pickDesktopUploadFiles(
  options: PickOptions
): Promise<File[] | null> {
  const picked = await ResultAsync.fromPromise(
    invoke<NativeStagedUploadData[]>('pick_desktop_upload_files', {
      multiple: options.multiple ?? false,
      accept: options.accept ?? [],
    }),
    (error) => error
  );
  if (picked.isErr()) {
    Telemetry.error(picked.error, { surface: 'desktop-upload-picker' });
    return null;
  }
  const files = await Promise.all(picked.value.map(pickedFile));
  return files.filter((file): file is File => file !== null);
}

/** A picked file as the upload pipeline takes it; see the module comment. */
async function pickedFile(item: NativeStagedUploadData): Promise<File | null> {
  const path = item.previewPath;
  if (path && item.size !== null && item.size < NATIVE_UPLOAD_MIN_BYTES) {
    const read = await readLocalFile(path, item);
    if (read) return read;
  }
  return createNativeStagedUploadFile('desktop-file', item);
}

/** Reads a picked file through the asset protocol, which streams it. */
async function readLocalFile(
  path: string,
  item: NativeStagedUploadData
): Promise<File | null> {
  const response = await ResultAsync.fromPromise(
    webviewFetch(convertFileSrc(path)),
    (error) => error
  );
  if (response.isErr() || !response.value.ok) return null;
  const blob = await ResultAsync.fromPromise(
    response.value.blob(),
    (error) => error
  );
  if (blob.isErr()) return null;
  return new File([blob.value], item.name ?? '', {
    type: item.mimeType ?? blob.value.type,
    lastModified: item.lastModified ?? undefined,
  });
}

/**
 * Picks files for an upload: in the desktop app with the native picker, and
 * otherwise through `openFileInput`, which must deliver its own files (an
 * input's `change`). Resolves to what the native picker returned, or empty
 * when the file input opened.
 *
 * Call it inside the click that asks: a browser opens a file input only then.
 */
export async function pickUploadFilesOrOpenInput(
  openFileInput: () => void,
  options: PickOptions = {}
): Promise<File[]> {
  if (!pickerAvailable) {
    openFileInput();
    return [];
  }
  const startedAt = performance.now();
  const files = await pickDesktopUploadFiles(options);
  if (files !== null) return files;
  if (performance.now() - startedAt < INPUT_FALLBACK_WINDOW_MS) openFileInput();
  return [];
}
