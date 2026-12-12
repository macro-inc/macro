import type { EntityDragData } from '@entity';
import { describe, expect, it } from 'vitest';
import {
  base64ToBlob,
  claimsOfficeDocumentClipboard,
  extractClipboardHtmlImageUrl,
  extractClipboardImageFiles,
  shouldPreferClipboardImages,
} from './office-image-clipboard';
import {
  clampDroppedBox,
  classifyDataTransferDrag,
  detectRasterFormat,
  extractDraggedImageEntities,
  extractSafeImageUrlFromHtml,
  filterImageFiles,
  hasDraggedFiles,
  isImageFile,
  normalizeImageForEngine,
} from './office-image-drop-core';

const PNG_HEADER = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00,
]);
const JPEG_HEADER = new Uint8Array([0xff, 0xd8, 0xff, 0xe0]);
const GIF_HEADER = new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61]);
const WEBP_HEADER = new Uint8Array([
  0x52, 0x49, 0x46, 0x46, 0x00, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50,
]);
const BMP_HEADER = new Uint8Array([0x42, 0x4d, 0x00, 0x00]);

function imageDragEntity(
  id: string,
  name: string,
  fileType = 'png'
): EntityDragData {
  return {
    type: 'document',
    id,
    name,
    ownerId: 'owner-1',
    fileType,
    dragType: 'entity',
    operation: () => 'move',
  };
}

describe('office-image-drop-core', () => {
  it('identifies image files by MIME type or extension fallback', () => {
    expect(isImageFile({ type: 'image/png', name: 'chart.png' })).toBe(true);
    expect(isImageFile({ type: 'image/svg+xml', name: 'logo.svg' })).toBe(true);
    expect(isImageFile({ type: '', name: 'photo.WEBP' })).toBe(true);
    expect(
      isImageFile({ type: 'application/octet-stream', name: 'scan.jpeg' })
    ).toBe(true);
    expect(isImageFile({ type: 'application/pdf', name: 'report.pdf' })).toBe(
      false
    );
    expect(isImageFile({ type: 'text/plain', name: 'notes.png' })).toBe(false);
    expect(isImageFile({ type: '', name: 'README' })).toBe(false);
  });

  it('partitions mixed dropped files into images and skipped non-images', () => {
    const png = new File([PNG_HEADER], 'hero.png', { type: 'image/png' });
    const webp = new File([WEBP_HEADER], 'banner.webp', { type: 'image/webp' });
    const pdf = new File(['%PDF-1.4'], 'spec.pdf', { type: 'application/pdf' });
    const result = filterImageFiles([png, pdf, webp]);
    expect(result.images).toEqual([png, webp]);
    expect(result.skippedCount).toBe(1);
  });

  it('classifies OS files, non-image files, browser images, and ignores internal text drags', () => {
    expect(
      classifyDataTransferDrag({
        types: ['Files'],
        items: [{ kind: 'file', type: 'image/png' }],
      })
    ).toBe('image');

    // Empty item MIME on dragenter (common for .webp/.svg on some OSes) stays eligible.
    expect(
      classifyDataTransferDrag({
        types: ['Files'],
        items: [{ kind: 'file', type: '' }],
      })
    ).toBe('image');

    expect(
      classifyDataTransferDrag({
        types: ['Files'],
        items: [{ kind: 'file', type: 'application/pdf' }],
      })
    ).toBe('non-image-file');

    // Internal slide-rail / section-header / selection-pane drags only carry text/plain.
    expect(
      classifyDataTransferDrag({
        types: ['text/plain'],
        items: [{ kind: 'string', type: 'text/plain' }],
      })
    ).toBe('ignored');

    // Dragging selected rich text lacks text/uri-list, so it stays ignored.
    expect(
      classifyDataTransferDrag({
        types: ['text/html', 'text/plain'],
        items: [],
      })
    ).toBe('ignored');

    // Dragging an <img> from another browser tab sets both text/html and text/uri-list.
    expect(
      classifyDataTransferDrag({
        types: ['text/html', 'text/uri-list'],
        items: [],
      })
    ).toBe('external-html');

    // Internal Macro image drag respects the movement threshold.
    expect(
      classifyDataTransferDrag(
        {
          types: ['application/x-macro-internal', 'text/html'],
          items: [],
        },
        false
      )
    ).toBe('ignored');
    expect(
      classifyDataTransferDrag(
        {
          types: ['application/x-macro-internal', 'text/html'],
          items: [],
        },
        true
      )
    ).toBe('external-html');
  });

  it('detects file drags independently of image classification', () => {
    expect(hasDraggedFiles({ types: ['Files'] })).toBe(true);
    expect(
      hasDraggedFiles({ items: [{ kind: 'file', type: 'application/pdf' }] })
    ).toBe(true);
    expect(hasDraggedFiles({ types: ['text/plain'] })).toBe(false);
    expect(hasDraggedFiles(null)).toBe(false);
  });

  it('extracts only image documents from in-app Macro Drive entity drags', () => {
    const singleImage = imageDragEntity('img-1', 'diagram.png', 'png');
    expect(extractDraggedImageEntities(singleImage)).toEqual([
      { id: 'img-1', name: 'diagram.png', fileType: 'png' },
    ]);

    const markdownDoc = imageDragEntity('doc-1', 'Notes', 'md');
    expect(extractDraggedImageEntities(markdownDoc)).toEqual([]);

    const mixedSelection: EntityDragData = {
      ...singleImage,
      selection: {
        entities: () => [
          singleImage,
          markdownDoc,
          imageDragEntity('img-2', 'photo.jpg', 'jpg'),
        ],
        selected: () => [],
        clear: () => {},
      },
    };
    expect(extractDraggedImageEntities(mixedSelection)).toEqual([
      { id: 'img-1', name: 'diagram.png', fileType: 'png' },
      { id: 'img-2', name: 'photo.jpg', fileType: 'jpg' },
    ]);

    expect(extractDraggedImageEntities({ notAnEntity: true })).toEqual([]);
  });

  it('extracts only safe image URLs from dragged HTML markup', () => {
    expect(
      extractSafeImageUrlFromHtml(
        '<img src="https://example.com/pic.png" alt="x">'
      )
    ).toBe('https://example.com/pic.png');
    expect(
      extractSafeImageUrlFromHtml('<img src="data:image/png;base64,AAAA">')
    ).toBe('data:image/png;base64,AAAA');
    expect(
      extractSafeImageUrlFromHtml('<img src="DATA:image/png;base64,AAAA">')
    ).toBe('DATA:image/png;base64,AAAA');
    expect(
      extractSafeImageUrlFromHtml('<img src="javascript:alert(1)">')
    ).toBeUndefined();
    expect(
      extractSafeImageUrlFromHtml('<img src="file:///etc/passwd">')
    ).toBeUndefined();
    expect(
      extractSafeImageUrlFromHtml(
        '<img src="data:text/html,<script>1</script>">'
      )
    ).toBeUndefined();
    expect(extractSafeImageUrlFromHtml('<p>Just text</p>')).toBeUndefined();
  });

  it('sniffs raster headers and rasterizes unsupported formats to PNG', async () => {
    expect(detectRasterFormat(PNG_HEADER)).toBe('png');
    expect(detectRasterFormat(JPEG_HEADER)).toBe('jpeg');
    expect(detectRasterFormat(GIF_HEADER)).toBe('gif');
    expect(detectRasterFormat(WEBP_HEADER)).toBe('webp');
    expect(detectRasterFormat(BMP_HEADER)).toBe('bmp');
    expect(detectRasterFormat(new Uint8Array([1, 2, 3]))).toBeUndefined();

    const pngFile = new File([PNG_HEADER], 'ok.png', { type: 'image/png' });
    let rasterized = false;
    const passthrough = await normalizeImageForEngine(
      pngFile,
      'ok.png',
      ['png', 'jpeg', 'gif'],
      async () => {
        rasterized = true;
        return new Blob([PNG_HEADER], { type: 'image/png' });
      }
    );
    expect(rasterized).toBe(false);
    expect(passthrough).toBe(pngFile);

    const webpFile = new File([WEBP_HEADER], 'hero.webp', {
      type: 'image/webp',
    });
    const converted = await normalizeImageForEngine(
      webpFile,
      'hero.webp',
      ['png', 'jpeg', 'gif'],
      async () => {
        rasterized = true;
        return new Blob([PNG_HEADER], { type: 'image/png' });
      }
    );
    expect(rasterized).toBe(true);
    expect(converted.name).toBe('hero.png');
    expect(converted.type).toBe('image/png');
  });

  it('clamps dropped boxes inside slide bounds and cascades multi-image drops', () => {
    const bounds = { w: 720, h: 405 };
    const size = { w: 200, h: 100 };

    // Centered on drop point
    expect(clampDroppedBox({ x: 300, y: 200 }, size, bounds, 0)).toEqual({
      x: 200,
      y: 150,
      w: 200,
      h: 100,
    });

    // Clamped near top-left edge
    expect(clampDroppedBox({ x: 10, y: 10 }, size, bounds, 0)).toEqual({
      x: 0,
      y: 0,
      w: 200,
      h: 100,
    });

    // Clamped near bottom-right edge with cascade
    expect(clampDroppedBox({ x: 700, y: 400 }, size, bounds, 2)).toEqual({
      x: 520,
      y: 305,
      w: 200,
      h: 100,
    });

    // Second image cascades by 18pt
    expect(clampDroppedBox({ x: 300, y: 200 }, size, bounds, 1)).toEqual({
      x: 218,
      y: 168,
      w: 200,
      h: 100,
    });
  });

  it('extracts deduplicated clipboard images from items and files', () => {
    const screenshot = new File([PNG_HEADER], 'image.png', {
      type: 'image/png',
      lastModified: 100,
    });
    const pdf = new File(['%PDF'], 'doc.pdf', { type: 'application/pdf' });
    const extracted = extractClipboardImageFiles({
      items: [
        { kind: 'file', type: 'image/png', getAsFile: () => screenshot },
        { kind: 'file', type: 'application/pdf', getAsFile: () => pdf },
      ],
      files: [screenshot, pdf],
    });
    expect(extracted).toEqual([screenshot]);
  });

  it('prefers clipboard images over Finder filename text, except for Excel HTML tables', () => {
    const screenshot = new File([PNG_HEADER], 'chart.png', {
      type: 'image/png',
    });
    const finderCopy = {
      types: ['Files', 'text/plain'],
      files: [screenshot],
      getData: (type: string) => (type === 'text/plain' ? 'chart.png' : ''),
    };
    expect(shouldPreferClipboardImages(finderCopy)).toBe(true);
    expect(
      shouldPreferClipboardImages(finderCopy, { ignoreHtmlTables: true })
    ).toBe(true);

    // Excel/Sheets puts a bitmap preview alongside an HTML <table>.
    const excelTableCopy = {
      types: ['Files', 'text/plain', 'text/html'],
      files: [screenshot],
      getData: (type: string) =>
        type === 'text/html'
          ? '<table><tr><td>10</td><td>20</td></tr></table>'
          : '10\t20',
    };
    expect(
      shouldPreferClipboardImages(excelTableCopy, { ignoreHtmlTables: true })
    ).toBe(false);
  });

  it('extracts clipboard HTML image URL only when the HTML is an image copy (not prose)', () => {
    expect(
      extractClipboardHtmlImageUrl({
        getData: (type) =>
          type === 'text/html'
            ? '<meta charset="utf-8"><img src="https://example.com/photo.png" alt="Photo">'
            : '',
      })
    ).toBe('https://example.com/photo.png');

    // Rich prose with an inline icon should paste as prose, not replace with just the icon.
    expect(
      extractClipboardHtmlImageUrl({
        getData: (type) =>
          type === 'text/html'
            ? '<p>Hello <img src="https://example.com/icon.png"> world</p>'
            : '',
      })
    ).toBeUndefined();

    const blob = base64ToBlob('data:image/png;base64,iVBORw0K', 'image/png');
    expect(blob.type).toBe('image/png');
    expect(blob.size).toBe(6);
  });

  it('scopes document clipboard ownership away from comments, modals, inline previews, and inactive splits', () => {
    const root = document.createElement('div');
    const ribbon = document.createElement('button');
    const margin = document.createElement('div');
    margin.setAttribute('data-docx-margin', '');
    const composer = document.createElement('div');
    composer.setAttribute('contenteditable', 'true');
    const paragraph = document.createElement('p');
    composer.appendChild(paragraph);
    margin.appendChild(composer);
    root.appendChild(ribbon);
    root.appendChild(margin);
    document.body.appendChild(root);
    root.getBoundingClientRect = () => new DOMRect(0, 0, 800, 600);

    try {
      const activeSplit = { isPanelActive: () => true, isInlinePreview: false };

      // Ribbon button inside active split is claimed.
      expect(
        claimsOfficeDocumentClipboard(ribbon, {
          root,
          splitPanel: activeSplit,
          excludeSelector: '[data-docx-margin]',
        })
      ).toBe(true);

      // Descendant <p> inside a contenteditable comment composer is NEVER claimed.
      expect(
        claimsOfficeDocumentClipboard(paragraph, {
          root,
          splitPanel: activeSplit,
        })
      ).toBe(false);

      // Excluded margin subtree is NEVER claimed.
      expect(
        claimsOfficeDocumentClipboard(margin, {
          root,
          splitPanel: activeSplit,
          excludeSelector: '[data-docx-margin]',
        })
      ).toBe(false);

      // Inactive split pane NEVER claims clipboard events.
      expect(
        claimsOfficeDocumentClipboard(ribbon, {
          root,
          splitPanel: { isPanelActive: () => false },
        })
      ).toBe(false);

      // Inline preview NEVER claims document.body clipboard events.
      expect(
        claimsOfficeDocumentClipboard(document.body, {
          root,
          splitPanel: { isPanelActive: () => true, isInlinePreview: true },
        })
      ).toBe(false);

      // Body events are claimed when active and no modal dialog is open.
      expect(
        claimsOfficeDocumentClipboard(document.body, {
          root,
          splitPanel: activeSplit,
        })
      ).toBe(true);

      // Opening a modal dialog blocks body clipboard hijacking.
      const dialog = document.createElement('div');
      dialog.setAttribute('role', 'dialog');
      document.body.appendChild(dialog);
      try {
        expect(
          claimsOfficeDocumentClipboard(document.body, {
            root,
            splitPanel: activeSplit,
          })
        ).toBe(false);
      } finally {
        dialog.remove();
      }
    } finally {
      root.remove();
    }
  });
});
