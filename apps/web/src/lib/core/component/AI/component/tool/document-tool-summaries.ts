/**
 * What the presentation, canvas, and design tool rows say about a result:
 * counts read from the tools' descriptions, worded from the message catalog.
 */

import { t } from '@app/lib/i18n';

/** Slide count from the first line of a ReadPresentation description. */
export function describedSlideCount(content: string): number | undefined {
  const match = /^Presentation: (\d+) slides?/.exec(content);
  return match ? Number(match[1]) : undefined;
}

/** ReadPresentation's result: the slide count, else that it read it. */
export function readPresentationSummary(content: string): string {
  const count = describedSlideCount(content);
  return count === undefined
    ? t('aiToolRows.read')
    : t('aiToolRows.slides', { count });
}

/** EditPresentation's result: a copy, or how many changes it saved. */
export function editPresentationSummary(
  copy: boolean,
  changes: number
): string {
  if (copy && changes === 0) return t('aiToolRows.copied');
  return t('aiToolRows.changesSaved', { count: changes });
}

/** EditCanvas and ApplyCanvasEdits' result: how many operations applied. */
export function canvasEditSummary(operationsApplied: number): string {
  return t('aiToolRows.operations', { count: operationsApplied });
}

/** Page count from the first line of a ReadDesign description. */
export function describedPageCount(content: string): number | undefined {
  const firstLine = content.split('\n', 1)[0] ?? '';
  const match = /^Design: .* \((\d+) pages?\)$/.exec(firstLine);
  return match ? Number(match[1]) : undefined;
}

/** ReadDesign's result: the page count, else that it read it. */
export function readDesignSummary(content: string): string {
  const count = describedPageCount(content);
  return count === undefined
    ? t('aiToolRows.read')
    : t('aiToolRows.pages', { count });
}

/** Layer count from the first line of a ReadPhotoshopDocument description. */
export function describedLayerCount(content: string): number | undefined {
  const firstLine = content.split('\n', 1)[0] ?? '';
  const match = /^Photoshop document: .*, (\d+) layers?$/.exec(firstLine);
  return match ? Number(match[1]) : undefined;
}

/** Artboard count from the first line of a ReadIllustratorDocument description. */
export function describedArtboardCount(content: string): number | undefined {
  const match = /^Illustrator document: (\d+) artboards?,/.exec(content);
  return match ? Number(match[1]) : undefined;
}

/** ReadPhotoshopDocument's result: the layer count, else that it read it. */
export function photoshopSummary(content: string): string {
  const count = describedLayerCount(content);
  return count === undefined
    ? t('aiToolRows.read')
    : t('aiToolRows.layers', { count });
}

/** ReadIllustratorDocument's result: the artboard count, else that it read it. */
export function illustratorSummary(content: string): string {
  const count = describedArtboardCount(content);
  return count === undefined
    ? t('aiToolRows.read')
    : t('aiToolRows.artboards', { count });
}
