import '../../../index.css';
import '../PdfViewer/pdf_viewer.css';
import '../component/block.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { GlobalWorkerOptions, getDocument } from 'pdfjs-dist';
import PdfJsWorker from '../PdfViewer/pdfjs-worker?worker';
import { initializePdfViewer } from '../signal/pdfViewer';

const PAGES = 40;

/** What the browser test reads and does through `window.__pdf`. */
export type PdfProbe = {
  pages: number;
  /** The pages holding a drawn canvas. */
  drawn: () => number[];
  /** Canvas pixels per CSS pixel of a page's canvas; null until it settles. */
  density: (pageNumber: number) => number | null;
  /** A page's canvas width in pixels; null until it settles. */
  canvasWidth: (pageNumber: number) => number | null;
  scrollToPage: (pageNumber: number) => void;
  /** Zooms in as a pinch does: stretched at once, drawn again after. */
  zoomIn: (steps: number) => void;
  /** Text layer spans no longer in the page that something still holds. */
  heldDetachedTextSpans: () => number;
};

/** A letter-size PDF of `pages` pages of text, built here so the page needs no backend. */
function buildPdf(pages: number): Uint8Array {
  const objects: string[] = [];
  const pageIds = Array.from({ length: pages }, (_, index) => 4 + index * 2);
  objects[1] = '<< /Type /Catalog /Pages 2 0 R >>';
  objects[2] = `<< /Type /Pages /Kids [${pageIds.map((id) => `${id} 0 R`).join(' ')}] /Count ${pages} >>`;
  objects[3] = '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>';
  pageIds.forEach((id, index) => {
    const lines = Array.from(
      { length: 40 },
      (_, line) =>
        `BT /F1 11 Tf 54 ${740 - line * 17} Td (Page ${index + 1}, clause ${line + 1}: the parties agree to the terms set out below.) Tj ET`
    ).join('\n');
    objects[id] =
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents ${id + 1} 0 R >>`;
    objects[id + 1] =
      `<< /Length ${lines.length} >>\nstream\n${lines}\nendstream`;
  });
  let body = '%PDF-1.4\n';
  const offsets: number[] = [];
  for (let id = 1; id < objects.length; id++) {
    offsets[id] = body.length;
    body += `${id} 0 obj\n${objects[id]}\nendobj\n`;
  }
  const xref = body.length;
  body += `xref\n0 ${objects.length}\n0000000000 65535 f \n`;
  for (let id = 1; id < objects.length; id++)
    body += `${String(offsets[id]).padStart(10, '0')} 00000 n \n`;
  body += `trailer\n<< /Size ${objects.length} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return new TextEncoder().encode(body);
}

/** Weak references to every text layer span the viewer adds under `container`. */
function watchTextSpans(container: HTMLElement) {
  const spans: WeakRef<Element>[] = [];
  const observer = new MutationObserver((records) => {
    for (const record of records)
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        if (node.matches('.textLayer span')) spans.push(new WeakRef(node));
        for (const span of node.querySelectorAll('.textLayer span'))
          spans.push(new WeakRef(span));
      }
  });
  observer.observe(container, { childList: true, subtree: true });
  return spans;
}

/**
 * The PDF viewers as the PDF view makes them, over a 40-page PDF, with the
 * budget of the device the page runs on. `window.__pdf` reads which pages
 * hold a drawing and at what density, and zooms as a pinch does.
 */
async function open(mountpoint: HTMLElement) {
  GlobalWorkerOptions.workerPort = new PdfJsWorker();
  const documentProxy = await getDocument({
    data: buildPdf(PAGES),
    isEvalSupported: false,
  }).promise;
  const popup = initializePdfViewer();
  const root = initializePdfViewer(popup);
  root.mount(mountpoint, mountpoint);
  root.load(documentProxy);
  popup.load(documentProxy);

  const container = root.container();
  const textSpans = watchTextSpans(container);
  /**
   * The page's one canvas, once pdf.js has sized and shown it. While a page
   * draws again after a zoom it holds the old canvas beside a hidden new one.
   */
  const settledCanvas = (pageNumber: number) => {
    const canvases = container.querySelectorAll<HTMLCanvasElement>(
      `.page[data-page-number="${pageNumber}"] canvas`
    );
    const canvas = canvases.length === 1 ? canvases[0] : undefined;
    if (!canvas || canvas.hidden || canvas.width === 0) return undefined;
    const cssWidth = canvas.getBoundingClientRect().width;
    return cssWidth > 0 ? { canvas, cssWidth } : undefined;
  };
  const probe: PdfProbe = {
    pages: PAGES,
    drawn: () =>
      [...container.querySelectorAll<HTMLElement>('.page')]
        .filter((page) =>
          [...page.querySelectorAll('canvas')].some(
            (canvas) => canvas.width > 0
          )
        )
        .map((page) => Number(page.dataset.pageNumber)),
    density: (pageNumber: number) => {
      const settled = settledCanvas(pageNumber);
      return settled ? settled.canvas.width / settled.cssWidth : null;
    },
    canvasWidth: (pageNumber: number) =>
      settledCanvas(pageNumber)?.canvas.width ?? null,
    scrollToPage: (pageNumber: number) => {
      const page = container.querySelector<HTMLElement>(
        `.page[data-page-number="${pageNumber}"]`
      );
      if (page) container.scrollTop = page.offsetTop;
    },
    zoomIn: (steps: number) => root.zoomIn(steps),
    heldDetachedTextSpans: () =>
      textSpans.filter((span) => {
        const node = span.deref();
        return node !== undefined && !node.isConnected;
      }).length,
  };
  Reflect.set(window, '__pdf', probe);
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const mountpoint = document.getElementById('root');
if (mountpoint) await open(mountpoint);
