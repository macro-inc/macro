import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { isEntityDragData } from '@entity';

/** Recognized raster image formats understood natively by Office engines. */
export type RasterImageFormat = 'png' | 'jpeg' | 'gif' | 'webp' | 'bmp';

/** Drag kinds recognized on an Office editor surface. */
export type OfficeDragKind =
  | 'image'
  | 'non-image-file'
  | 'external-html'
  | 'ignored';

export type DataTransferItemLike = {
  kind: string;
  type: string;
};

export type DataTransferLike = {
  types?: ArrayLike<string>;
  items?: ArrayLike<DataTransferItemLike>;
  files?: ArrayLike<{ type?: string; name?: string }>;
};

export type DraggedImageEntity = {
  id: string;
  name: string;
  fileType: string;
};

const IMAGE_EXTENSIONS = new Set([
  'png',
  'jpg',
  'jpeg',
  'gif',
  'webp',
  'bmp',
  'svg',
  'avif',
  'ico',
  'tif',
  'tiff',
]);

const ALLOWED_IMAGE_HTML_PROTOCOLS = new Set(['http:', 'https:', 'blob:']);

/** Whether a file-like value looks like an image by MIME type or extension. */
export function isImageFile(file: { type?: string; name?: string }): boolean {
  const mime = (file.type ?? '').trim().toLowerCase();
  if (mime.startsWith('image/')) return true;
  if (mime && mime !== 'application/octet-stream') return false;
  const name = file.name ?? '';
  const dot = name.lastIndexOf('.');
  if (dot < 0 || dot === name.length - 1) return false;
  const ext = name.slice(dot + 1).toLowerCase();
  return IMAGE_EXTENSIONS.has(ext);
}

/** Partitions dropped files into supported images and skipped non-images. */
export function filterImageFiles(files: readonly File[]): {
  images: File[];
  skippedCount: number;
} {
  const images: File[] = [];
  let skippedCount = 0;
  for (const file of files) {
    if (isImageFile(file)) images.push(file);
    else skippedCount++;
  }
  return { images, skippedCount };
}

/**
 * Classifies an HTML5 drag event for an Office editor surface.
 *
 * Non-file internal drags (such as slide-rail or selection-pane reordering,
 * which carry only `text/plain`) return `'ignored'` so they are never
 * intercepted or blocked.
 */
export function classifyDataTransferDrag(
  dt: DataTransferLike | null | undefined,
  internalThresholdExceeded = false
): OfficeDragKind {
  if (!dt) return 'ignored';
  const types = dt.types ? Array.from(dt.types) : [];
  const items = dt.items ? Array.from(dt.items) : [];
  const fileItems = items.filter((item) => item.kind === 'file');

  if (fileItems.length > 0) {
    const anyImageOrUnknown = fileItems.some((item) => {
      const mime = item.type.trim().toLowerCase();
      return mime === '' || mime.startsWith('image/');
    });
    return anyImageOrUnknown ? 'image' : 'non-image-file';
  }

  if (types.includes('Files')) {
    const files = dt.files ? Array.from(dt.files) : [];
    if (files.length === 0) return 'image';
    return files.some((file) => isImageFile(file)) ? 'image' : 'non-image-file';
  }

  if (types.includes('application/x-macro-internal')) {
    if (!internalThresholdExceeded) return 'ignored';
    return types.includes('text/html') ? 'external-html' : 'ignored';
  }

  // Dragging an <img> from another browser tab populates both text/html and
  // text/uri-list; plain/rich text drags lack text/uri-list.
  if (types.includes('text/html') && types.includes('text/uri-list')) {
    return 'external-html';
  }

  return 'ignored';
}

/** True when a native drag carries OS files (regardless of image/non-image). */
export function hasDraggedFiles(
  dt: DataTransferLike | null | undefined
): boolean {
  if (!dt) return false;
  if (dt.types && Array.from(dt.types).includes('Files')) return true;
  if (dt.items && Array.from(dt.items).some((item) => item.kind === 'file')) {
    return true;
  }
  return Boolean(dt.files && dt.files.length > 0);
}

/**
 * Extracts image documents from an in-app `@thisbeyond/solid-dnd` entity drag.
 * Returns an empty array for non-image entities so Office editors never
 * swallow unrelated Drive/sidebar drags.
 */
export function extractDraggedImageEntities(
  data: unknown
): DraggedImageEntity[] {
  if (!isEntityDragData(data)) return [];
  const items = data.selection?.entities() ?? [data];
  const images: DraggedImageEntity[] = [];
  for (const item of items) {
    if (item.type !== 'document') continue;
    const fileType = item.fileType ?? '';
    if (fileTypeToBlockName(fileType) !== 'image') continue;
    images.push({
      id: item.id,
      name: item.name || 'Picture',
      fileType,
    });
  }
  return images;
}

/** Whether a URL uses a safe image scheme (`http:`, `https:`, `blob:`, or `data:image/`). */
export function normalizeSafeImageUrl(raw: string): string | undefined {
  const src = raw.trim();
  if (!src) return undefined;
  if (src.toLowerCase().startsWith('data:')) {
    return /^data:image\/[a-z0-9.+-]+(?:;[^,]*)?,/i.test(src) ? src : undefined;
  }
  try {
    const parsed = new URL(src);
    if (!ALLOWED_IMAGE_HTML_PROTOCOLS.has(parsed.protocol)) return undefined;
    return parsed.href;
  } catch {
    return undefined;
  }
}

/**
 * Extracts a safe image `src` URL from dragged `text/html` markup (e.g., an
 * `<img>` dragged from another browser tab). Rejects unsafe schemes.
 */
export function extractSafeImageUrlFromHtml(html: string): string | undefined {
  if (!html || typeof DOMParser === 'undefined') return undefined;
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const src = doc.querySelector('img')?.getAttribute('src');
  return src ? normalizeSafeImageUrl(src) : undefined;
}

function matchesBytesAt(
  bytes: Uint8Array,
  offset: number,
  expected: readonly number[]
): boolean {
  if (bytes.length < offset + expected.length) return false;
  for (let i = 0; i < expected.length; i++) {
    if (bytes[offset + i] !== expected[i]) return false;
  }
  return true;
}

const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a] as const;
const JPEG_MAGIC = [0xff, 0xd8, 0xff] as const;
const GIF87_MAGIC = [0x47, 0x49, 0x46, 0x38, 0x37, 0x61] as const;
const GIF89_MAGIC = [0x47, 0x49, 0x46, 0x38, 0x39, 0x61] as const;
const RIFF_MAGIC = [0x52, 0x49, 0x46, 0x46] as const;
const WEBP_MAGIC = [0x57, 0x45, 0x42, 0x50] as const;
const BMP_MAGIC = [0x42, 0x4d] as const;

/** Sniffs the actual raster container format from leading magic bytes. */
export function detectRasterFormat(
  bytes: Uint8Array
): RasterImageFormat | undefined {
  if (matchesBytesAt(bytes, 0, PNG_MAGIC)) return 'png';
  if (matchesBytesAt(bytes, 0, JPEG_MAGIC)) return 'jpeg';
  if (
    matchesBytesAt(bytes, 0, GIF87_MAGIC) ||
    matchesBytesAt(bytes, 0, GIF89_MAGIC)
  ) {
    return 'gif';
  }
  if (
    matchesBytesAt(bytes, 0, RIFF_MAGIC) &&
    matchesBytesAt(bytes, 8, WEBP_MAGIC)
  ) {
    return 'webp';
  }
  if (matchesBytesAt(bytes, 0, BMP_MAGIC)) return 'bmp';
  return undefined;
}

const FORMAT_TO_MIME: Record<RasterImageFormat, string> = {
  png: 'image/png',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  bmp: 'image/bmp',
};

/** Default browser rasterizer that converts WebP/SVG/BMP/AVIF into PNG. */
async function rasterizeBlobToPng(blob: Blob, name = ''): Promise<Blob> {
  let width = 0;
  let height = 0;
  let source: CanvasImageSource | undefined;
  let cleanup: () => void = () => {};

  const isSvg =
    blob.type === 'image/svg+xml' || name.toLowerCase().endsWith('.svg');

  if (typeof createImageBitmap === 'function' && !isSvg) {
    try {
      const bitmap = await createImageBitmap(blob);
      width = bitmap.width;
      height = bitmap.height;
      source = bitmap;
      cleanup = () => bitmap.close();
    } catch {
      // Fall back to HTMLImageElement decode (e.g. extension-only SVG or empty MIME).
    }
  }

  if (!source) {
    const typedBlob =
      isSvg && blob.type !== 'image/svg+xml'
        ? new Blob([blob], { type: 'image/svg+xml' })
        : blob;
    const url = URL.createObjectURL(typedBlob);
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error('Could not decode image'));
      el.src = url;
    }).catch((error) => {
      URL.revokeObjectURL(url);
      throw error;
    });
    width = img.naturalWidth || img.width;
    height = img.naturalHeight || img.height;
    source = img;
    cleanup = () => URL.revokeObjectURL(url);
  }

  try {
    if (width <= 0 || height <= 0) {
      throw new Error('Image has empty dimensions');
    }
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('Canvas 2D context unavailable');
    ctx.drawImage(source, 0, 0, width, height);
    const png = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, 'image/png')
    );
    if (!png) throw new Error('Could not encode PNG');
    return png;
  } finally {
    cleanup();
  }
}

/** Reads raw bytes from a Blob or File (with FileReader fallback for jsdom). */
export async function readBlobBytes(
  blob: Blob
): Promise<Uint8Array<ArrayBuffer>> {
  if (typeof blob.arrayBuffer === 'function') {
    return new Uint8Array(await blob.arrayBuffer());
  }
  if (typeof FileReader !== 'undefined') {
    const buffer = await new Promise<ArrayBuffer>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () =>
        reader.result instanceof ArrayBuffer
          ? resolve(reader.result)
          : reject(new Error('Could not read blob'));
      reader.onerror = () => reject(new Error('Could not read blob'));
      reader.readAsArrayBuffer(blob);
    });
    return new Uint8Array(buffer);
  }
  return new Uint8Array(await new Response(blob).arrayBuffer());
}

/**
 * Ensures an image blob is in one of the raster formats accepted natively by
 * an Office engine. Supported formats pass through untouched; others (such as
 * WebP or SVG) are rasterized to PNG.
 */
export async function normalizeImageForEngine(
  file: Blob,
  name: string,
  accepted: readonly RasterImageFormat[],
  rasterize: (
    blob: Blob,
    fileName: string
  ) => Promise<Blob> = rasterizeBlobToPng
): Promise<File> {
  const bytes = await readBlobBytes(file);
  const format = detectRasterFormat(bytes);
  if (format && accepted.includes(format)) {
    const mime = FORMAT_TO_MIME[format];
    if (file instanceof File && file.type === mime) return file;
    return new File([bytes], name || `image.${format}`, { type: mime });
  }

  const png = await rasterize(file, name);
  const baseName = (name || 'Picture').replace(/\.[^.]+$/, '');
  return new File([png], `${baseName}.png`, { type: 'image/png' });
}

/** Encodes a Blob to a raw base64 string (without a `data:` prefix). */
export async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = await readBlobBytes(blob);
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return btoa(binary);
}

/**
 * Computes a clamped box centered on `at` inside a `[0, slideW] x [0, slideH]`
 * surface, applying a small cascade offset for multi-image drops.
 */
export function clampDroppedBox(
  at: { x: number; y: number },
  size: { w: number; h: number },
  bounds: { w: number; h: number },
  cascadeIndex = 0,
  cascadeStep = 18
): { x: number; y: number; w: number; h: number } {
  const maxX = Math.max(0, bounds.w - size.w);
  const maxY = Math.max(0, bounds.h - size.h);
  const offset = cascadeIndex * cascadeStep;
  const x = Math.min(maxX, Math.max(0, at.x - size.w / 2 + offset));
  const y = Math.min(maxY, Math.max(0, at.y - size.h / 2 + offset));
  return { x, y, w: size.w, h: size.h };
}
