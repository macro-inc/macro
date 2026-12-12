import { isEditableInput } from '@core/util/isEditableInput';
import {
  extractSafeImageUrlFromHtml,
  isImageFile,
  normalizeImageForEngine,
  normalizeSafeImageUrl,
} from './office-image-drop-core';

const MAX_FETCHED_IMAGE_BYTES = 25 * 1024 * 1024;
const IMAGE_FETCH_TIMEOUT_MS = 15_000;

export type ClipboardDataLike = {
  types?: ArrayLike<string>;
  items?: ArrayLike<{
    kind: string;
    type: string;
    getAsFile?: () => File | null;
  }>;
  files?: ArrayLike<File>;
  getData?: (format: string) => string;
};

/**
 * Synchronously extracts image `File`s from a `paste` event's `clipboardData`.
 * Reads both `clipboardData.items` (where browser screenshots and Chrome/Safari
 * "Copy Image" place blobs) and `clipboardData.files` (Finder copies), while
 * avoiding duplicates when a runtime populates both.
 */
export function extractClipboardImageFiles(
  data: ClipboardDataLike | null | undefined
): File[] {
  if (!data) return [];
  const files: File[] = [];
  const seen = new Set<string>();
  const add = (file: File | null | undefined) => {
    if (!file || !isImageFile(file)) return;
    const fingerprint = `${file.name}:${file.size}:${file.type}:${file.lastModified}`;
    if (seen.has(fingerprint)) return;
    seen.add(fingerprint);
    files.push(file);
  };

  if (data.items) {
    for (let i = 0; i < data.items.length; i++) {
      const item = data.items[i];
      if (item.kind === 'file') {
        add(item.getAsFile?.());
      }
    }
  }
  if (data.files) {
    for (let i = 0; i < data.files.length; i++) {
      add(data.files[i]);
    }
  }
  return files;
}

/**
 * Whether a paste payload should be treated as an image paste rather than
 * plain-text paste.
 *
 * macOS Finder file copies and browser "Copy Image" often include both an
 * image blob and a `text/plain` filename or URL. Spreadsheets additionally
 * guard against Excel/Google Sheets copies, which pair a bitmap preview with
 * an HTML `<table>`.
 */
export function shouldPreferClipboardImages(
  data: ClipboardDataLike | null | undefined,
  options?: { ignoreHtmlTables?: boolean }
): boolean {
  if (!data) return false;
  if (extractClipboardImageFiles(data).length === 0) return false;
  if (options?.ignoreHtmlTables) {
    const html = data.getData?.('text/html') ?? '';
    if (/<table\b/i.test(html)) return false;
  }
  return true;
}

/**
 * Extracts a safe `<img src="...">` URL from clipboard `text/html` when the
 * HTML represents an image copy rather than rich text prose.
 */
export function extractClipboardHtmlImageUrl(
  data: ClipboardDataLike | null | undefined
): string | undefined {
  const html = data?.getData?.('text/html') ?? '';
  if (!html) return undefined;
  const src = extractSafeImageUrlFromHtml(html);
  if (!src) return undefined;
  if (typeof DOMParser !== 'undefined') {
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const text = (doc.body?.textContent ?? '').trim();
    if (text.length > 0 && text !== src) return undefined;
  }
  return src;
}

/** Fetches a safe `http:`/`https:`/`blob:`/`data:image/` URL into an image `File`. */
export async function fetchSafeImageAsFile(
  src: string,
  fallbackName = 'Picture'
): Promise<File | undefined> {
  const safeSrc = normalizeSafeImageUrl(src);
  if (!safeSrc) return undefined;
  try {
    const isRemote =
      safeSrc.startsWith('http://') || safeSrc.startsWith('https://');
    const init: RequestInit = isRemote
      ? {
          credentials: 'omit',
          signal:
            typeof AbortSignal !== 'undefined' && 'timeout' in AbortSignal
              ? AbortSignal.timeout(IMAGE_FETCH_TIMEOUT_MS)
              : undefined,
        }
      : {};
    const response = await fetch(safeSrc, init);
    if (!response.ok) return undefined;
    const contentLength = Number(response.headers.get('content-length') ?? 0);
    if (
      Number.isFinite(contentLength) &&
      contentLength > MAX_FETCHED_IMAGE_BYTES
    ) {
      return undefined;
    }
    const blob = await response.blob();
    if (blob.size > MAX_FETCHED_IMAGE_BYTES) return undefined;
    if (!blob.type.toLowerCase().startsWith('image/')) return undefined;
    let filename = fallbackName;
    if (!safeSrc.toLowerCase().startsWith('data:')) {
      try {
        const last = new URL(safeSrc).pathname.split('/').pop();
        if (last) filename = decodeURIComponent(last);
      } catch {}
    }
    const ext = blob.type.split('/')[1]?.split('+')[0] || 'png';
    if (!filename.includes('.')) filename = `${filename}.${ext}`;
    return new File([blob], filename, { type: blob.type });
  } catch {
    return undefined;
  }
}

/** Converts a base64 string (or `data:` URL) into a `Blob`. */
export function base64ToBlob(data: string, contentType = 'image/png'): Blob {
  const payload = data.includes('base64,')
    ? data.slice(data.indexOf('base64,') + 'base64,'.length)
    : data;
  const binary = atob(payload.replace(/\s+/g, ''));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return new Blob([bytes], { type: contentType });
}

let globalClipboardGeneration = 0;
let globalCopyTrackerInstalled = false;

function ensureGlobalCopyTracker() {
  if (globalCopyTrackerInstalled || typeof document === 'undefined') return;
  globalCopyTrackerInstalled = true;
  const bump = () => {
    globalClipboardGeneration++;
  };
  document.addEventListener('copy', bump, true);
  document.addEventListener('cut', bump, true);
}

/**
 * Installs the document-level copy/cut tracker eagerly and returns a new
 * generation token. Call synchronously inside a copy handler *before* any
 * async work so any later copy/cut anywhere in the document invalidates
 * slower in-flight clipboard writes.
 */
export function advanceClipboardGeneration(): number {
  ensureGlobalCopyTracker();
  return ++globalClipboardGeneration;
}

/** Whether no newer copy/cut has occurred since `generation` was captured. */
export function isClipboardGenerationCurrent(generation: number): boolean {
  return generation === globalClipboardGeneration;
}

/**
 * Writes an image as `image/png` (the universally accepted ClipboardItem MIME
 * across Chromium, WebKit, and Firefox) alongside optional HTML/text payloads.
 * Aborts if any subsequent copy/cut event fires or `extra.shouldWrite()`
 * returns false while PNG normalization is in flight.
 */
export async function writeImageToClipboard(
  blob: Blob,
  extra?: {
    html?: string;
    text?: string;
    expectedGeneration?: number;
    shouldWrite?: () => boolean;
  }
): Promise<boolean> {
  if (
    typeof navigator === 'undefined' ||
    !navigator.clipboard?.write ||
    typeof ClipboardItem === 'undefined'
  ) {
    return false;
  }
  ensureGlobalCopyTracker();
  const generation = extra?.expectedGeneration ?? globalClipboardGeneration;
  try {
    const png = await normalizeImageForEngine(blob, 'Picture.png', ['png']);
    if (!isClipboardGenerationCurrent(generation)) {
      return false;
    }
    if (extra?.shouldWrite && !extra.shouldWrite()) {
      return false;
    }
    const payload: Record<string, Blob> = {
      'image/png': png,
    };
    if (extra?.html !== undefined) {
      payload['text/html'] = new Blob([extra.html], { type: 'text/html' });
    }
    if (extra?.text !== undefined) {
      payload['text/plain'] = new Blob([extra.text], { type: 'text/plain' });
    }
    await navigator.clipboard.write([new ClipboardItem(payload)]);
    return true;
  } catch {
    return false;
  }
}

/**
 * Whether an element (or any ancestor) is a text/rich-text input control,
 * including descendant `<p>`/`<span>` nodes inside a `contenteditable` root.
 */
export function isEditableControlElement(
  target: Element | null | undefined
): boolean {
  if (!target) return false;
  if (isEditableInput(target)) return true;
  if (target instanceof HTMLElement && target.isContentEditable) return true;
  const host = target.closest('[contenteditable]');
  return host !== null && host.getAttribute('contenteditable') !== 'false';
}

export type OfficeDocumentClipboardScope = {
  /** The editor's root container. */
  root: HTMLElement | undefined;
  /** Optional SplitPanel context when mounted inside Macro's split layout. */
  splitPanel?: {
    isPanelActive: () => boolean;
    isInlinePreview?: boolean;
  };
  /** Optional selector matching excluded subtrees (e.g. comment margins/footers). */
  excludeSelector?: string;
};

/**
 * Determines whether a document-level clipboard event (`copy`/`cut`/`paste` or
 * `before*`) belongs to an Office editor (Slides/Word) rather than a text
 * input, comment composer, modal dialog, inline preview, or inactive split tab.
 */
export function claimsOfficeDocumentClipboard(
  target: EventTarget | null,
  scope: OfficeDocumentClipboardScope
): boolean {
  const { root, splitPanel, excludeSelector } = scope;
  if (!root || !root.isConnected) return false;

  if (splitPanel) {
    if (!splitPanel.isPanelActive()) return false;
  } else if (root.closest('[inert], .split-panel-inactive')) {
    return false;
  }

  const el =
    target instanceof Element
      ? target
      : target instanceof Node
        ? target.parentElement
        : null;
  if (!el) return false;
  if (isEditableControlElement(el)) return false;
  if (el.closest('[role="dialog"], [aria-modal="true"]')) return false;
  if (excludeSelector && el.closest(excludeSelector)) return false;

  if (root.contains(el)) return true;

  const isBodyOrHtml =
    el === el.ownerDocument.body || el === el.ownerDocument.documentElement;
  if (!isBodyOrHtml) return false;

  // An inline preview shares its host's panel and must never claim body focus.
  if (splitPanel?.isInlinePreview) return false;

  // Never hijack body-targeted clipboard events while a modal dialog is open.
  if (
    el.ownerDocument.querySelector(
      '[role="dialog"]:not([aria-hidden="true"]), [aria-modal="true"]:not([aria-hidden="true"])'
    )
  ) {
    return false;
  }

  const rect = root.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0;
}

/**
 * Reads image files from the Async Clipboard API (`navigator.clipboard.read`),
 * preferring `image/png` when an item offers multiple image representations.
 */
export async function readAsyncClipboardImages(options?: {
  ignoreHtmlTables?: boolean;
}): Promise<File[]> {
  if (typeof navigator === 'undefined' || !navigator.clipboard?.read) {
    return [];
  }
  try {
    const items = await navigator.clipboard.read();
    if (options?.ignoreHtmlTables) {
      for (const item of items) {
        if (!item.types.includes('text/html')) continue;
        const html = await (await item.getType('text/html')).text();
        if (/<table\b/i.test(html)) return [];
      }
    }
    const files: File[] = [];
    for (const item of items) {
      const imageType = item.types.includes('image/png')
        ? 'image/png'
        : item.types.find((t) => t.startsWith('image/'));
      if (!imageType) continue;
      const blob = await item.getType(imageType);
      const ext = imageType.split('/')[1]?.split('+')[0] || 'png';
      files.push(new File([blob], `Picture.${ext}`, { type: imageType }));
    }
    return files;
  } catch {
    return [];
  }
}
