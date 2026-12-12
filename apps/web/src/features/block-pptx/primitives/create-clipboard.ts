/**
 * Copy, cut, and paste of shapes, slides, text, and pictures.
 *
 * Shapes and slides travel as engine payloads (self-contained JSON with the
 * parts they use, so they paste into other decks too). The system clipboard
 * gets their text, plus an HTML marker naming the payload kept here, so
 * pasting back into a presentation restores the shapes rather than text.
 */

import {
  advanceClipboardGeneration,
  base64ToBlob,
  extractClipboardHtmlImageUrl,
  extractClipboardImageFiles,
  fetchSafeImageAsFile,
  isClipboardGenerationCurrent,
  shouldPreferClipboardImages,
  writeImageToClipboard,
} from '@core/component/OfficeImageDrop/office-image-clipboard';
import { fireAndForget } from '@core/util/fireAndForget';
import type { PresentationEngine } from '../context/pptx-editor-context';
import type { EditorCommands } from './create-editor-commands';
import type { PresentationSession } from './create-presentation-session';
import type { SlideEditor } from './create-slide-editor';

const MARKER = 'data-macro-pptx-clip';

interface Clip {
  token: string;
  kind: 'shapes' | 'slides';
  /** The engine payload. */
  payload: Promise<string>;
  /** Pastes so far, to offset repeated pastes onto the same slide. */
  pastes: number;
  /** Where the shapes came from. */
  slide?: number;
}

/** One clipboard per tab, shared by every open presentation. */
let current: Clip | undefined;

function newToken() {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function markerHtml(token: string, text: string) {
  const escaped = text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
  return `<meta charset="utf-8"><span ${MARKER}="${token}">${escaped || '&nbsp;'}</span>`;
}

function tokenIn(html: string | undefined): string | undefined {
  if (!html) return undefined;
  return new RegExp(`${MARKER}="([^"]+)"`).exec(html)?.[1];
}

export interface ClipboardOptions {
  engine: PresentationEngine;
  session: PresentationSession;
  editor: SlideEditor;
  commands: EditorCommands;
  notifyError: (message: string) => void;
  /** Slide ids selected in the slide rail, when it has focus. */
  railSelection: () => number[] | undefined;
}

export function createClipboard(options: ClipboardOptions) {
  const { engine, session, editor, commands } = options;

  const shapesText = () =>
    editor
      .selection()
      .flatMap((s) => [
        ...(s.paragraphs ?? []).map((p) => p.text.replaceAll('\u000b', '\n')),
        ...(s.table?.rows ?? []).map((r) => r.join('\t')),
      ])
      .join('\n');

  /** Copies the selection into `data` (a copy event's), or the async clipboard. */
  function copy(data?: DataTransfer | null): boolean {
    const slides = options.railSelection();
    if (slides && slides.length > 0) {
      advanceClipboardGeneration();
      const token = newToken();
      current = {
        token,
        kind: 'slides',
        payload: engine.copySlides(slides),
        pastes: 0,
      };
      write(data, token, '');
      return true;
    }
    const s = session.currentSlide();
    const shapes = editor.selection();
    if (!s || shapes.length === 0) return false;
    const token = newToken();
    current = {
      token,
      kind: 'shapes',
      payload: engine.copyShapes(
        s.index,
        shapes.map((x) => x.id)
      ),
      pastes: 0,
      slide: s.id,
    };
    current.payload.catch(() => {
      options.notifyError('Those shapes could not be copied.');
    });
    const text = shapesText();
    write(data, token, text);

    // When copying a single picture shape, also publish a real image/png on
    // the system clipboard so pasting into Word, Spreadsheet, or external apps
    // works alongside native Slides shape paste.
    const clipboardGen = advanceClipboardGeneration();
    if (shapes.length === 1 && shapes[0].kind === 'picture') {
      const payloadPromise = current.payload;
      fireAndForget(
        (async () => {
          try {
            const raw = await payloadPromise;
            if (
              current?.token !== token ||
              !isClipboardGenerationCurrent(clipboardGen)
            ) {
              return;
            }
            const parsed = JSON.parse(raw) as {
              parts?: Array<{ contentType?: string; data?: string }>;
            };
            const imagePart = parsed.parts?.find(
              (part) => part.contentType?.startsWith('image/') && part.data
            );
            if (!imagePart?.data || !imagePart.contentType) return;
            const blob = base64ToBlob(imagePart.data, imagePart.contentType);
            await writeImageToClipboard(blob, {
              html: markerHtml(token, text),
              text,
              expectedGeneration: clipboardGen,
              shouldWrite: () => current?.token === token,
            });
          } catch {
            // Native in-tab clipboard already succeeded.
          }
        })(),
        'pptx-copy-picture'
      );
    }
    return true;
  }

  function write(
    data: DataTransfer | null | undefined,
    token: string,
    text: string
  ) {
    if (data) {
      data.setData('text/plain', text);
      data.setData('text/html', markerHtml(token, text));
      return;
    }
    // Called from a button: no copy event to write into.
    try {
      void navigator.clipboard
        ?.write([
          new ClipboardItem({
            'text/plain': new Blob([text], { type: 'text/plain' }),
            'text/html': new Blob([markerHtml(token, text)], {
              type: 'text/html',
            }),
          }),
        ])
        .catch(() => {});
    } catch {
      // The in-tab clipboard still works.
    }
  }

  async function cut(data?: DataTransfer | null) {
    const slides = options.railSelection();
    if (!copy(data)) return;
    if (slides && slides.length > 0) await commands.deleteSlides(slides);
    else await editor.deleteSelected();
  }

  /** Pastes our own payload; returns false when the token is not ours. */
  async function pasteClip(token: string | undefined): Promise<boolean> {
    const clip = current;
    if (!clip || (token !== undefined && token !== clip.token)) return false;
    const s = session.currentSlide();
    if (!s) return true;
    let payload: string;
    try {
      payload = await clip.payload;
    } catch {
      return true;
    }
    clip.pastes++;
    if (clip.kind === 'slides') {
      const result = await session.apply([
        { op: 'pasteSlides', after: s.id, payload },
      ]);
      const first = result?.created[0]?.slide;
      if (first !== undefined) commands.goToSlideId(first);
      return true;
    }
    // Pasting onto the source slide offsets each copy, as PowerPoint does.
    const offset = clip.slide === s.id ? 12 * clip.pastes : 0;
    const result = await session.apply([
      {
        op: 'pasteShapes',
        slide: s.id,
        payload,
        dx: offset,
        dy: offset,
      },
    ]);
    const ids = (result?.created ?? [])
      .filter((c) => c.slide === s.id && c.shape !== undefined)
      .map((c) => c.shape!);
    if (ids.length > 0) editor.setSelection(ids);
    return true;
  }

  /** Pastes picture(s) or text from outside (new picture(s) or a text box). */
  async function pasteForeign(
    images: File[],
    text: string | undefined,
    htmlImageUrl?: string
  ) {
    const targetSlideId = session.currentSlide()?.id;
    if (images.length > 0) {
      for (let i = 0; i < images.length; i++) {
        if (
          targetSlideId !== undefined &&
          session.currentSlide()?.id !== targetSlideId
        ) {
          return;
        }
        const image = images[i];
        await commands.insertImage(
          image,
          image.name || 'Picture',
          undefined,
          i
        );
      }
      return;
    }
    if (htmlImageUrl) {
      const fetched = await fetchSafeImageAsFile(htmlImageUrl, 'Picture');
      if (
        targetSlideId !== undefined &&
        session.currentSlide()?.id !== targetSlideId
      ) {
        return;
      }
      if (fetched) {
        await commands.insertImage(fetched, fetched.name || 'Picture');
        return;
      }
    }
    if (!text) return;
    const s = session.currentSlide();
    if (!s) return;
    const size = { w: 400, h: 60 };
    const result = await session.apply([
      {
        op: 'addShape',
        slide: s.id,
        shape: { kind: 'textBox', text: text.replace(/\r\n?/g, '\n') },
        x: 60,
        y: 60,
        ...size,
      },
    ]);
    const id = result?.created[0]?.shape;
    if (id !== undefined) editor.select(id);
  }

  /** Handles a paste event on the stage (not while typing). */
  async function pasteEvent(data: DataTransfer | null) {
    if (!data) return;
    // Read clipboard synchronously before any await clears DataTransfer.
    const html = data.getData('text/html');
    const text = data.getData('text/plain');
    const images = shouldPreferClipboardImages(data, { ignoreHtmlTables: true })
      ? extractClipboardImageFiles(data)
      : [];
    const htmlImageUrl =
      images.length === 0 ? extractClipboardHtmlImageUrl(data) : undefined;

    const token = tokenIn(html);
    if (token && (await pasteClip(token))) return;
    await pasteForeign(images, text, htmlImageUrl);
  }

  /** Paste from a button or menu: reads the async clipboard when allowed. */
  async function pasteCommand() {
    try {
      const items = await navigator.clipboard.read();
      let htmlImageUrl: string | undefined;
      let hasHtmlTable = false;
      for (const item of items) {
        if (item.types.includes('text/html')) {
          const html = await (await item.getType('text/html')).text();
          if (/<table\b/i.test(html)) hasHtmlTable = true;
          const token = tokenIn(html);
          if (token && (await pasteClip(token))) return;
          if (!htmlImageUrl) {
            htmlImageUrl = extractClipboardHtmlImageUrl({
              getData: (type) => (type === 'text/html' ? html : ''),
            });
          }
        }
      }
      const files: File[] = [];
      let text: string | undefined;
      for (const item of items) {
        const imageType = item.types.includes('image/png')
          ? 'image/png'
          : item.types.find((t) => t.startsWith('image/'));
        if (imageType && !hasHtmlTable) {
          const ext = imageType.split('/')[1]?.split('+')[0] || 'png';
          files.push(
            new File([await item.getType(imageType)], `Picture.${ext}`, {
              type: imageType,
            })
          );
        } else if (item.types.includes('text/plain')) {
          text = await (await item.getType('text/plain')).text();
        }
      }
      if (files.length > 0) {
        await pasteForeign(files, undefined);
        return;
      }
      if (editor.editing() && text) {
        await editor.typeText(text);
        return;
      }
      await pasteForeign(files, text, htmlImageUrl);
    } catch {
      // No clipboard permission: what this tab copied still pastes.
      await pasteClip(undefined);
    }
  }

  /**
   * Paste from the touch text bar: only the clipboard's plain text, into
   * the text being edited. Copied slides or shapes never paste from there.
   */
  async function pasteText() {
    if (!editor.editing()) return;
    const text = await navigator.clipboard.readText();
    if (text) await editor.typeText(text);
  }

  return {
    copy,
    cut,
    pasteEvent,
    pasteCommand,
    pasteText,
    /** Whether this tab holds something to paste. */
    hasClip: () => !!current,
  };
}

export type PresentationClipboard = ReturnType<typeof createClipboard>;
