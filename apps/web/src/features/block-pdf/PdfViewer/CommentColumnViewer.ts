import { PDFViewer } from 'pdfjs-dist/web/pdf_viewer';
import {
  type CommentColumnLayout,
  layOutCommentColumn,
  type PdfCommentColumn,
} from './comment-column';

/**
 * pdf.js's viewer with room kept on the page's right for comments, laid out
 * by `layOutCommentColumn` whenever the zoom, the viewer's size, the pages'
 * sizes or the presence of comments changes. It reports the column it chose
 * as a `commentcolumnchange` event.
 */
export class CommentColumnViewer extends PDFViewer {
  #hasThreads = false;
  #column: PdfCommentColumn = 'none';
  /** A fit was asked for while the viewer had no width to fit the page in. */
  #fitPending = false;

  constructor(options: ConstructorParameters<typeof PDFViewer>[0]) {
    super(options);
    this.eventBus.on('scalechanging', () => this.#layOut(false));
    // Pages take the first page's size until pdf.js has read each of them.
    this.eventBus.on('pagesloaded', () => this.#layOut(false));
  }

  setHasCommentThreads(hasThreads: boolean) {
    if (hasThreads === this.#hasThreads) return;
    this.#hasThreads = hasThreads;
    this.#fit();
  }

  /** Lays the comments out again for the viewer's current size. */
  updateCommentColumn(): PdfCommentColumn {
    if (this.#fitPending) this.#fit();
    else this.#layOut(false);
    return this.#column;
  }

  override _setScale(value: unknown, noScroll = false) {
    if (value === 'auto' && !this.container.clientWidth) {
      this._currentScaleValue = 'auto';
      this.#fitPending = true;
      return;
    }
    if (value === 'auto' && this.#layOut(true, noScroll)) return;
    super._setScale(value, noScroll);
  }

  #fit() {
    this.#fitPending = this.container.clientWidth === 0;
    if (this.#fitPending) return;
    if (this._currentScaleValue === 'auto') this._setScale('auto');
    else this.#layOut(false);
  }

  /** Returns whether it fitted the page itself. */
  #layOut(fitAutomatically: boolean, noScroll = false): boolean {
    const page = this._pages?.[this._currentPageNumber - 1];
    if (!page || this.isInPresentationMode || !this.container.clientWidth)
      return false;
    const layout = layOutCommentColumn({
      hasThreads: this.#hasThreads,
      viewerWidth: this.container.clientWidth,
      viewerHeight: this.container.clientHeight,
      pageWidth: page.width / page.scale,
      pageHeight: page.height / page.scale,
      widestPageWidth: this.#widestPageWidth(),
      zoom: fitAutomatically ? 'auto' : page.scale,
    });
    this.#apply(layout);
    if (!fitAutomatically || layout.column === 'none') return false;
    this._setScaleUpdatePages(layout.scale, 'auto', noScroll, true);
    return true;
  }

  #widestPageWidth(): number {
    let widest = 0;
    for (const page of this._pages ?? []) {
      widest = Math.max(widest, page.width / page.scale);
    }
    return widest;
  }

  #apply(layout: CommentColumnLayout) {
    if (this.viewer instanceof HTMLElement) {
      this.viewer.style.paddingRight =
        layout.padding > 0 ? `${layout.padding}px` : '';
    }
    if (layout.column === this.#column) return;
    this.#column = layout.column;
    this.eventBus.dispatch('commentcolumnchange', {
      source: this,
      column: layout.column,
    });
  }
}
