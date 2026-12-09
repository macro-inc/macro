/**
 * Export ▸ slides as pictures: PNG or JPEG, for the current slide, the
 * selected slides, or all of them, at HD, Full HD, or 4K width. One slide
 * downloads as a picture; several download as a zip of `SlideN` pictures.
 */

import type { DeckOutline } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';
import { zipSync } from 'fflate';
import { createSignal, Show } from 'solid-js';
import type { PresentationEngine } from '../context/pptx-editor-context';
import {
  baseName,
  EXPORT_WIDTHS,
  type ExportScope,
  exportIndexes,
  type ImageFormat,
  slideFileName,
} from '../core/export-images';
import { slidePicture } from '../primitives/export-pictures';
import { DialogRadio, DialogRadioGroup, DialogSelect } from './dialog-controls';

export function ExportDialog(props: {
  engine: PresentationEngine;
  deck: DeckOutline;
  current: number;
  /** Selected slides (indexes) in the rail. */
  selected: number[];
  fileName: string;
  download: (bytes: Uint8Array, fileName: string, mimeType?: string) => void;
  notifyError: (message: string) => void;
  onClose: () => void;
}) {
  const [format, setFormat] = createSignal<ImageFormat>('png');
  const [scope, setScope] = createSignal<ExportScope>('current');
  const [width, setWidth] = createSignal(1920);
  const [progress, setProgress] = createSignal<[number, number]>();
  const indexes = () =>
    exportIndexes(
      scope(),
      props.current,
      props.selected,
      props.deck.slides.length
    );

  const run = async () => {
    const list = indexes();
    if (list.length === 0) return;
    const mime = format() === 'png' ? 'image/png' : 'image/jpeg';
    try {
      setProgress([0, list.length]);
      if (list.length === 1) {
        const bytes = await slidePicture(
          props.engine,
          list[0],
          width(),
          format()
        );
        props.download(
          bytes,
          slideFileName(props.fileName, list[0], format(), true),
          mime
        );
      } else {
        const files: Record<string, Uint8Array> = {};
        for (const [n, index] of list.entries()) {
          files[slideFileName(props.fileName, index, format(), false)] =
            await slidePicture(props.engine, index, width(), format());
          setProgress([n + 1, list.length]);
        }
        // Pictures are compressed already; store them.
        const zip = zipSync(files, { level: 0 });
        props.download(
          zip,
          `${baseName(props.fileName)}.zip`,
          'application/zip'
        );
      }
      props.onClose();
    } catch {
      props.notifyError('The slides could not be exported.');
      setProgress(undefined);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      class="w-[min(420px,94vw)]"
    >
      <div class="relative flex flex-col gap-4 p-4" data-testid="pptx-export">
        <h2 class="font-semibold text-ink text-sm">Export as pictures</h2>
        <fieldset class="flex flex-col gap-1.5">
          <legend class="mb-1.5 font-medium text-ink-muted text-xs">
            File type
          </legend>
          <DialogRadioGroup
            label="File type"
            value={format()}
            onChange={(v) => setFormat(v as ImageFormat)}
          >
            <DialogRadio
              value="png"
              label="PNG Portable Network Graphics"
              testId="pptx-export-png"
            />
            <DialogRadio
              value="jpeg"
              label="JPEG File Interchange Format"
              testId="pptx-export-jpeg"
            />
          </DialogRadioGroup>
        </fieldset>
        <fieldset class="flex flex-col gap-1.5">
          <legend class="mb-1.5 font-medium text-ink-muted text-xs">
            Slides
          </legend>
          <DialogRadioGroup
            label="Slides"
            value={scope()}
            onChange={(v) => setScope(v as ExportScope)}
          >
            <DialogRadio
              value="current"
              label="Just this one"
              testId="pptx-export-current"
            />
            <DialogRadio
              value="selected"
              label={`Selected slides (${props.selected.length})`}
              disabled={props.selected.length < 2}
              testId="pptx-export-selected"
            />
            <DialogRadio
              value="all"
              label={`All slides (${props.deck.slides.length})`}
              testId="pptx-export-all"
            />
          </DialogRadioGroup>
        </fieldset>
        <div class="flex items-center justify-between gap-2 text-ink-muted text-xs">
          Size
          <DialogSelect
            label="Size"
            testId="pptx-export-width"
            options={EXPORT_WIDTHS.map((w) => ({
              value: String(w.value),
              label: w.label,
            }))}
            value={String(width())}
            onChange={(v) => setWidth(Number(v))}
            class="w-auto"
          />
        </div>
        <div class="flex items-center justify-end gap-2">
          <Show when={progress()}>
            {(p) => (
              <span
                class="mr-auto text-ink-muted text-xs"
                data-testid="pptx-export-progress"
              >
                Exporting {p()[0]} of {p()[1]}…
              </span>
            )}
          </Show>
          <Button size="sm" variant="ghost" onClick={props.onClose}>
            Cancel
          </Button>
          <Button
            size="sm"
            variant="primary"
            data-testid="pptx-export-run"
            disabled={!!progress() || indexes().length === 0}
            onClick={() => fireAndForget(run(), 'pptx-export')}
          >
            Export
          </Button>
        </div>
        <Button
          aria-label="Close"
          tooltip="Close"
          size="icon-sm"
          variant="ghost"
          class="absolute top-3 right-3"
          onClick={props.onClose}
        >
          <X class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </div>
    </Dialog>
  );
}
