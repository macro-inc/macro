import {
  advanceClipboardGeneration,
  base64ToBlob,
  writeImageToClipboard,
} from '@core/component/OfficeImageDrop/office-image-clipboard';
import { normalizeImageForEngine } from '@core/component/OfficeImageDrop/office-image-drop-core';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type CellSelection,
  selectionBounds,
} from '@macro-inc/spreadsheet/grid-selection';
import {
  type DrawingPlacement,
  parseChartReference,
  type SheetChart,
  type SheetDrawing,
} from '@macro-inc/spreadsheet/sheet-drawings';
import { uploadOfficeAsset } from '@queries/storage/office-runtime';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { WorkbookCalculation } from '../core/calculation';
import {
  type ChartLayout,
  type ChartSettings,
  type ChartTypeId,
  chartFromLayout,
  chartLayout,
  chartType,
  chartTypeProblem,
  dataRegion,
  guessLayout,
  layoutSeries,
  withChartType,
} from '../core/chart-builder';
import { createChartReader } from '../core/chart-data';
import { MAX_IMAGE_BYTES, storedImage } from '../core/image-data';
import {
  formatCellAddress,
  SPREADSHEET_MAX_COLUMNS,
} from '../core/spreadsheet-document';
import type { SpreadsheetStore } from './create-spreadsheet-store';

/** A new chart's size: Excel's 5 by 3 inches at 96 dots per inch. */
const CHART_SIZE = { width: 480, height: 288 };
/** A new image fits in this box at 100% zoom. */
const IMAGE_BOX = { width: 640, height: 480 };

const SHEET_IMAGE_MARKER = 'data-macro-sheet-image';

type CopiedSheetImage = {
  token: string;
  imageKey: string;
  dataUrl: string;
  width?: number;
  height?: number;
  description?: string;
  fromRow: number;
  fromColumn: number;
  pastes: number;
};

let copiedSheetImage: CopiedSheetImage | undefined;

function extractSheetImageToken(html: string | undefined): string | undefined {
  if (!html) return undefined;
  return new RegExp(`${SHEET_IMAGE_MARKER}="([^"]+)"`).exec(html)?.[1];
}

function escapeHtmlAttr(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

const quoteSheet = (name: string) => `'${name.replaceAll("'", "''")}'`;

function rangeText(sheet: string, home: string, layout: ChartLayout) {
  const start = formatCellAddress(layout.range.top, layout.range.left);
  const end = formatCellAddress(layout.range.bottom, layout.range.right);
  const cells = start === end ? start : `${start}:${end}`;
  return sheet.toLowerCase() === home.toLowerCase()
    ? cells
    : `${quoteSheet(sheet)}!${cells}`;
}

/** A natural image size scaled to fit `IMAGE_BOX`. */
async function imageSize(file: Blob) {
  try {
    const bitmap = await createImageBitmap(file);
    const { width, height } = bitmap;
    bitmap.close();
    const ratio = Math.min(
      1,
      IMAGE_BOX.width / width,
      IMAGE_BOX.height / height
    );
    return {
      width: Math.max(2, Math.round(width * ratio)),
      height: Math.max(2, Math.round(height * ratio)),
    };
  } catch {
    return { width: 320, height: 240 };
  }
}

/**
 * Creating, placing and changing the active sheet's images and charts. Each
 * change is one metadata write, so one undo step.
 */
export function createDrawingActions(options: {
  documentId?: string;
  store: SpreadsheetStore;
  canEdit: Accessor<boolean>;
  selection: Accessor<CellSelection>;
  values: Accessor<WorkbookCalculation>;
  setNotice: (message: string) => void;
  /** Called with a new drawing, to select and show it. */
  onCreated: (id: string) => void;
  uploadAsset?: typeof uploadOfficeAsset;
}) {
  const [editing, setEditing] = createSignal<string>();
  const drawings = () => options.store.activeSheet().metadata?.drawings ?? [];
  const write = (next: SheetDrawing[], images?: Record<string, string>) => {
    const metadata = options.store.activeSheet().metadata;
    options.store.setMetadata(
      { ...metadata, drawings: next.length ? next : undefined },
      images
    );
  };
  const uniqueId = (prefix: string) => {
    const used = new Set(drawings().map((drawing) => drawing.id));
    for (;;) {
      const id = `${prefix}-${crypto.randomUUID().slice(0, 8)}`;
      if (!used.has(id)) return id;
    }
  };
  const nextName = (kind: string) => {
    const names = new Set(drawings().map((drawing) => drawing.name));
    for (let index = drawings().length + 1; ; index++)
      if (!names.has(`${kind} ${index}`)) return `${kind} ${index}`;
  };
  // Cells as charts read them: calculated values, or literal cells.
  const read = () =>
    createChartReader(
      options.store.workbook,
      options.values,
      options.store.activeSheetId()
    );

  function insertChart(type: ChartTypeId) {
    if (!options.canEdit()) return;
    const sheet = options.store.activeSheet();
    const reader = read();
    const value = (row: number, column: number) =>
      reader({ top: row, bottom: row, left: column, right: column })?.[0];
    const region = dataRegion(
      (row, column) =>
        !!sheet.cells[formatCellAddress(row, column)]?.value.trim(),
      selectionBounds(options.selection()),
      { rows: sheet.layout.rowCount, columns: sheet.layout.columnCount }
    );
    if (!region) {
      options.setNotice(
        'Select the cells to chart, or a cell in a table of data.'
      );
      return;
    }
    const layout = guessLayout(region, value, type);
    const problem = chartTypeProblem(type, layoutSeries(type, layout));
    if (problem) {
      options.setNotice(problem);
      return;
    }
    const chart = chartFromLayout(type, sheet.name, layout);
    if (!chart) {
      options.setNotice('The selected cells have no values to chart.');
      return;
    }
    // A chart of one series is titled with its name, as in Excel.
    const series = chart.plots[0].series;
    const name =
      series.length === 1 && series[0].nameRef !== undefined
        ? reader(parseChartReference(chart.references[series[0].nameRef])!)
            ?.map((item) => item.text)
            .join(' ')
            .trim()
        : undefined;
    const id = uniqueId('chart');
    write([
      ...drawings(),
      {
        id,
        type: 'chart',
        name: nextName('Chart'),
        // Beside the data, as Excel places a new chart.
        from: {
          row: region.top,
          column: Math.min(SPREADSHEET_MAX_COLUMNS - 1, region.right + 2),
          x: 0,
          y: 0,
        },
        ...CHART_SIZE,
        chart: { ...chart, ...(name && { title: name }) },
      },
    ]);
    options.onCreated(id);
  }

  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  async function insertImage(
    file: File,
    anchor?: { row: number; column: number; x?: number; y?: number }
  ) {
    if (disposed || !options.canEdit()) return;
    const targetSheetId = options.store.activeSheetId();
    const isOffice = options.store.isOfficeWorkbook();
    if (!isOffice && file.size > MAX_IMAGE_BYTES * 4) {
      options.setNotice('Choose an image up to 2 MB.');
      return;
    }
    let normalized: File;
    try {
      normalized = await normalizeImageForEngine(file, file.name, [
        'png',
        'jpeg',
        'gif',
        'webp',
        'bmp',
      ]);
    } catch {
      options.setNotice('Choose a PNG, JPEG, GIF, WebP or BMP image.');
      return;
    }
    if (
      disposed ||
      !options.canEdit() ||
      options.store.activeSheetId() !== targetSheetId
    ) {
      return;
    }
    const size = await imageSize(normalized);
    if (
      disposed ||
      !options.canEdit() ||
      options.store.activeSheetId() !== targetSheetId
    ) {
      return;
    }
    const cell = anchor ?? options.selection().anchor;
    const from = {
      row: cell.row,
      column: cell.column,
      x: anchor?.x ?? 0,
      y: anchor?.y ?? 0,
    };
    const description = file.name.replace(/\.[^.]+$/, '').slice(0, 1_000);
    const name = nextName('Picture');

    if (isOffice) {
      if (!options.documentId) {
        options.setNotice('Unable to upload image for this workbook.');
        return;
      }
      const upload = options.uploadAsset ?? uploadOfficeAsset;
      let uploaded: Awaited<ReturnType<typeof uploadOfficeAsset>>;
      try {
        uploaded = await upload(
          options.documentId,
          normalized,
          normalized.type || 'image/png'
        );
      } catch (error) {
        options.setNotice(
          error instanceof Error ? error.message : 'Unable to upload image.'
        );
        return;
      }
      if (
        disposed ||
        !options.canEdit() ||
        options.store.activeSheetId() !== targetSheetId
      ) {
        return;
      }
      const previewUrl = URL.createObjectURL(normalized);
      const beforeCount = drawings().length;
      let inserted: string | undefined;
      try {
        inserted = options.store.insertOfficeImage({
          asset: {
            blob_ref: uploaded.blobRef,
            sha256: uploaded.sha256,
            content_type: uploaded.contentType,
            byte_len: uploaded.byteLen,
          },
          previewUrl,
          from,
          ...size,
          name,
          description,
        });
      } catch (error) {
        URL.revokeObjectURL(previewUrl);
        options.setNotice(
          error instanceof Error ? error.message : 'Unable to insert image.'
        );
        return;
      }
      if (!inserted) {
        URL.revokeObjectURL(previewUrl);
        return;
      }
      const created = drawings()[beforeCount] ?? drawings().at(-1);
      if (created) options.onCreated(created.id);
      return;
    }

    if (normalized.size > MAX_IMAGE_BYTES) {
      options.setNotice('Choose an image up to 2 MB.');
      return;
    }
    const image = storedImage(new Uint8Array(await normalized.arrayBuffer()));
    if (!image) {
      options.setNotice('Choose a PNG, JPEG, GIF, WebP or BMP image.');
      return;
    }
    const id = uniqueId('image');
    write(
      [
        ...drawings(),
        {
          id,
          type: 'image',
          name,
          image: image.key,
          description,
          from,
          ...size,
        },
      ],
      { [image.key]: image.url }
    );
    options.onCreated(id);
  }

  function placeDrawing(id: string, placement: DrawingPlacement) {
    if (!options.canEdit()) return;
    write(
      drawings().map((drawing) =>
        drawing.id === id
          ? {
              ...drawing,
              from: placement.from,
              to: placement.to,
              width: placement.width,
              height: placement.height,
            }
          : drawing
      )
    );
  }

  function deleteDrawing(id: string) {
    if (!options.canEdit()) return;
    write(drawings().filter((drawing) => drawing.id !== id));
  }

  /** The dialog's settings for a chart. */
  function chartSettings(id: string): ChartSettings | undefined {
    const drawing = drawings().find((value) => value.id === id);
    if (drawing?.type !== 'chart') return;
    const home = options.store.activeSheet().name;
    const found = chartLayout(drawing.chart, home);
    return {
      type: chartType(drawing.chart),
      title: drawing.chart.title ?? '',
      legend: drawing.chart.legend ?? 'none',
      range: found ? rangeText(found.sheet, home, found.layout) : '',
      orientation: found?.layout.orientation ?? 'columns',
      firstRow: found?.layout.firstRow ?? true,
      firstColumn: found?.layout.firstColumn ?? true,
    };
  }

  /**
   * Apply the dialog to a chart. Its data is read again from the range when
   * the range or its reading changed. Macro then writes the chart on export,
   * in place of the part Excel saved. Returns an error to show, if any.
   */
  function applyChart(id: string, settings: ChartSettings): string | undefined {
    if (!options.canEdit()) return;
    const drawing = drawings().find((value) => value.id === id);
    if (drawing?.type !== 'chart') return;
    const before = chartSettings(id);
    const home = options.store.activeSheet().name;
    let chart: SheetChart = drawing.chart;
    const dataChanged =
      !!before &&
      (settings.range.trim() !== before.range ||
        settings.orientation !== before.orientation ||
        settings.firstRow !== before.firstRow ||
        settings.firstColumn !== before.firstColumn);
    if (dataChanged) {
      const target = parseChartReference(settings.range.trim());
      if (!target) return 'Enter the cells to chart, like A1:C7.';
      const type = settings.type ?? 'column';
      const layout = {
        range: target,
        orientation: settings.orientation,
        firstRow: settings.firstRow,
        firstColumn: settings.firstColumn,
      };
      const problem = chartTypeProblem(type, layoutSeries(type, layout));
      if (problem) return problem;
      const rebuilt = chartFromLayout(
        type,
        target.sheet ?? home,
        layout,
        chart
      );
      if (!rebuilt)
        return 'Those cells have no values beside their names and labels.';
      chart = rebuilt;
    } else if (settings.type && settings.type !== before?.type) {
      const changed = withChartType(chart, settings.type);
      if (!changed)
        return chartTypeProblem(
          settings.type,
          chart.plots.flatMap((plot) => plot.series).length
        );
      chart = changed;
    }
    const { source: _source, pivot: _pivot, ...rest } = chart;
    write(
      drawings().map((value) =>
        value.id === id
          ? {
              ...value,
              chart: {
                ...rest,
                title: settings.title.trim() || undefined,
                legend:
                  settings.legend === 'none' ? undefined : settings.legend,
              },
            }
          : value
      )
    );
  }

  function copyImageDrawing(id: string, data: DataTransfer | null): boolean {
    const drawing = drawings().find((value) => value.id === id);
    if (!drawing || drawing.type !== 'image') return false;
    const dataUrl = options.store.image(drawing.image);
    if (!dataUrl) return false;
    const token = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
    copiedSheetImage = {
      token,
      imageKey: drawing.image,
      dataUrl,
      width: drawing.width,
      height: drawing.height,
      description: drawing.description,
      fromRow: drawing.from.row,
      fromColumn: drawing.from.column,
      pastes: 0,
    };
    const alt = escapeHtmlAttr(
      drawing.description ?? drawing.name ?? 'Picture'
    );
    const html = `<meta charset="utf-8"><img ${SHEET_IMAGE_MARKER}="${token}" src="${dataUrl}" alt="${alt}"/>`;
    data?.setData('text/html', html);
    const mimeMatch = /^data:(image\/[a-z0-9.+-]+);base64,/i.exec(dataUrl);
    const clipboardGen = advanceClipboardGeneration();
    if (mimeMatch) {
      const blob = base64ToBlob(dataUrl, mimeMatch[1]);
      fireAndForget(
        writeImageToClipboard(blob, {
          html,
          expectedGeneration: clipboardGen,
          shouldWrite: () => copiedSheetImage?.token === token,
        }),
        'spreadsheet-copy-image'
      );
    } else if (dataUrl.startsWith('blob:')) {
      fireAndForget(
        fetch(dataUrl)
          .then((response) => response.blob())
          .then((blob) =>
            writeImageToClipboard(blob, {
              html,
              expectedGeneration: clipboardGen,
              shouldWrite: () => copiedSheetImage?.token === token,
            })
          ),
        'spreadsheet-copy-image'
      );
    }
    return true;
  }

  function cutImageDrawing(id: string, data: DataTransfer | null): boolean {
    if (!copyImageDrawing(id, data)) return false;
    if (options.canEdit()) deleteDrawing(id);
    return true;
  }

  function pasteImageDrawing(data: DataTransfer | null): boolean {
    if (!options.canEdit() || !copiedSheetImage) return false;
    const token = extractSheetImageToken(data?.getData('text/html'));
    if (!token || token !== copiedSheetImage.token) return false;
    const { anchor } = options.selection();
    copiedSheetImage.pastes++;
    const sameAnchor =
      anchor.row === copiedSheetImage.fromRow &&
      anchor.column === copiedSheetImage.fromColumn;
    const offset = sameAnchor ? 24 * copiedSheetImage.pastes : 0;

    if (options.store.isOfficeWorkbook()) {
      const descriptor = options.store.officeAssetDescriptor(
        copiedSheetImage.imageKey
      );
      if (!descriptor) return false;
      const beforeCount = drawings().length;
      options.store.insertOfficeImage({
        asset: descriptor,
        from: {
          row: anchor.row,
          column: anchor.column,
          x: offset,
          y: offset,
        },
        width: copiedSheetImage.width ?? 320,
        height: copiedSheetImage.height ?? 240,
        name: nextName('Picture'),
        description: copiedSheetImage.description,
      });
      const created = drawings()[beforeCount] ?? drawings().at(-1);
      if (created) options.onCreated(created.id);
      return true;
    }

    const id = uniqueId('image');
    write(
      [
        ...drawings(),
        {
          id,
          type: 'image',
          name: nextName('Picture'),
          image: copiedSheetImage.imageKey,
          description: copiedSheetImage.description,
          from: {
            row: anchor.row,
            column: anchor.column,
            x: offset,
            y: offset,
          },
          width: copiedSheetImage.width ?? 320,
          height: copiedSheetImage.height ?? 240,
        },
      ],
      { [copiedSheetImage.imageKey]: copiedSheetImage.dataUrl }
    );
    options.onCreated(id);
    return true;
  }

  return {
    editing,
    setEditing,
    insertChart,
    insertImage,
    copyImageDrawing,
    cutImageDrawing,
    pasteImageDrawing,
    placeDrawing,
    deleteDrawing,
    chartSettings,
    applyChart,
  };
}
