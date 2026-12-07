/**
 * The editor on a phone, as PowerPoint and Google Slides lay it out: a top
 * bar (Undo, Redo, the slide's place, Present, and the file's commands), the
 * slide at full width, the filmstrip under it, and a bottom toolbar whose
 * buttons open the Format pane or a sheet of the ribbon's commands. Notes and
 * the status bar stay on larger screens. These bars sit in the page's flow
 * (not floating over content), so their actions are plain ghost buttons
 * rather than chrome islands.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import {
  holdPhoneFocus,
  OfficeCommandSheet,
  OfficePhoneBar,
  OfficeSheet,
} from '@core/component/OfficeRibbon/phone';
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ChatText from '@icon/system/regular/chat-text.svg';
import Check from '@icon/system/regular/check.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import DotsThreeVertical from '@icon/system/regular/dots-three-vertical.svg';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import FloppyDisk from '@icon/system/regular/floppy-disk.svg';
import ImageSquare from '@icon/system/regular/image-square.svg';
import PencilSimple from '@icon/system/regular/pencil-simple.svg';
import Play from '@icon/system/regular/play.svg';
import Plus from '@icon/system/regular/plus.svg';
import Presentation from '@icon/system/regular/presentation.svg';
import Printer from '@icon/system/regular/printer.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import { Button } from '@ui';
import { type Component, createSignal, For, Show } from 'solid-js';
import type { EditorLayoutProps } from '../../components/editor-layout';
import { RibbonProvider } from '../../components/ribbon/ribbon';

/** A ribbon tab's commands in a sheet, with the ribbon's tabs above them. */
function CommandSheet(props: {
  layout: EditorLayoutProps;
  onClose: () => void;
}) {
  return (
    <OfficeCommandSheet
      tabs={props.layout.tabs}
      activeTab={props.layout.activeTab}
      onTabChange={props.layout.onTabChange}
      keepFocus={props.layout.keepFocus}
      testId="pptx-phone-ribbon"
      onClose={props.onClose}
      provide={(content) => (
        <RibbonProvider env={props.layout.env}>{content()}</RibbonProvider>
      )}
    />
  );
}

/** Save, Print, Export and Download, which the desktop shows by the ribbon. */
function FileSheet(props: { layout: EditorLayoutProps; onClose: () => void }) {
  const rows: {
    label: () => string;
    icon: Component<{ class?: string }>;
    run: () => void;
    testId: string;
  }[] = [
    {
      label: () => props.layout.saveLabel,
      icon: FloppyDisk,
      run: props.layout.onSave,
      testId: 'pptx-phone-save',
    },
    {
      label: () => 'Print',
      icon: Printer,
      run: props.layout.onPrint,
      testId: 'pptx-print-open',
    },
    {
      label: () => 'Export slides as pictures',
      icon: ImageSquare,
      run: props.layout.onExport,
      testId: 'pptx-export-open',
    },
    {
      label: () => 'Download .pptx',
      icon: DownloadSimple,
      run: props.layout.onDownload,
      testId: 'pptx-phone-download',
    },
  ];
  return (
    <OfficeSheet
      keepFocus={props.layout.keepFocus}
      label="File"
      testId="pptx-phone-file"
      onClose={props.onClose}
    >
      <MobileDrawer.ScrollBody>
        <div class="flex flex-col px-2 pb-3">
          <For each={rows}>
            {(row) => (
              <Button
                variant="ghost"
                size="lg"
                class="justify-start"
                data-testid={row.testId}
                onClick={() => {
                  props.onClose();
                  row.run();
                }}
              >
                <row.icon class="size-5 shrink-0" />
                {row.label()}
              </Button>
            )}
          </For>
        </div>
      </MobileDrawer.ScrollBody>
    </OfficeSheet>
  );
}

export function PhoneEditorLayout(props: EditorLayoutProps) {
  const env = props.env;
  const [sheet, setSheet] = createSignal<'ribbon' | 'file' | null>(null);
  const hold = holdPhoneFocus(() => props.keepFocus);
  const openRibbon = (tab: string) => {
    props.onTabChange(tab);
    setSheet('ribbon');
  };
  const slideLabel = () => {
    const deck = env.deck();
    const slide = env.slide();
    if (!deck || !slide || props.masterActive) return '';
    return `${slide.index + 1} / ${deck.slides.length}`;
  };
  return (
    <>
      <div
        class="flex h-12 shrink-0 items-center gap-1 border-edge-muted border-b bg-panel px-2"
        data-testid="pptx-phone-top-bar"
        onPointerDown={hold}
        onMouseDown={hold}
      >
        <Show when={props.viewing && props.canEdit}>
          <Button
            size="sm"
            variant="secondary"
            data-testid="pptx-phone-edit"
            onClick={() => props.onViewing(false)}
          >
            <PencilSimple class="size-4 shrink-0" />
            Edit
          </Button>
        </Show>
        <Show when={!props.readonly}>
          <Button
            aria-label="Done editing"
            size="icon-md"
            variant="ghost"
            data-testid="pptx-phone-done"
            onClick={() => props.onViewing(true)}
          >
            <Check class="size-5 shrink-0" />
          </Button>
          <Button
            aria-label="Undo"
            size="icon-md"
            variant="ghost"
            disabled={!props.canUndo}
            onClick={props.onUndo}
          >
            <ArrowCounterClockwise class="size-5 shrink-0" />
          </Button>
          <Button
            aria-label="Redo"
            size="icon-md"
            variant="ghost"
            disabled={!props.canRedo}
            onClick={props.onRedo}
          >
            <ArrowClockwise class="size-5 shrink-0" />
          </Button>
        </Show>
        <span
          class="flex-1 text-center text-ink-muted text-sm tabular-nums"
          data-testid="pptx-status-slide"
        >
          {slideLabel()}
        </span>
        <Show when={!props.readonly && props.saveFailed}>
          <Button
            aria-label="Save failed: try again"
            size="icon-md"
            variant="ghost"
            data-testid="pptx-save-state"
            onClick={props.onSave}
          >
            <WarningIcon class="size-5 shrink-0 text-failure" />
          </Button>
        </Show>
        <Button
          aria-label="Present"
          size="sm"
          variant="primary"
          data-testid="pptx-present"
          onClick={() => env.present(true)}
        >
          <Play class="size-4 shrink-0" />
          Present
        </Button>
        <Button
          aria-label="File"
          size="icon-md"
          variant="ghost"
          data-testid="pptx-phone-file-open"
          onClick={() => setSheet('file')}
        >
          <DotsThreeVertical class="size-5 shrink-0" />
        </Button>
      </div>
      <Show when={props.sorterActive}>{props.sorter}</Show>
      <div
        class="relative flex min-h-0 flex-1"
        classList={{ hidden: props.sorterActive }}
      >
        {/* Slide Master view keeps its masters and layouts rail. */}
        <Show when={props.masterActive}>{props.rail}</Show>
        {props.stage}
        {props.panes}
      </div>
      {props.dataPanel}
      <Show when={!props.masterActive && !props.sorterActive}>
        {props.strip}
      </Show>
      <Show when={!props.readonly}>
        <OfficePhoneBar keepFocus={props.keepFocus} testId="pptx-phone-toolbar">
          <Button
            aria-label="Format"
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-format"
            // The editor's Escape guard reads these: an Escape before focus
            // reaches the sheet closes it instead of deselecting.
            aria-haspopup="dialog"
            aria-expanded={env.formatPaneOpen()}
            disabled={env.selection().length === 0}
            onClick={() => env.openFormatPane()}
          >
            <TextAa class="size-6 shrink-0" />
          </Button>
          <Button
            aria-label="Insert"
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-insert"
            onClick={() => openRibbon('insert')}
          >
            <Plus class="size-6 shrink-0" />
          </Button>
          <Button
            aria-label={props.masterActive ? 'New layout' : 'New slide'}
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-new-slide"
            onClick={props.onNewSlide}
          >
            <Presentation class="size-6 shrink-0" />
          </Button>
          <Show when={env.review}>
            {(review) => (
              <Button
                aria-label="Comments"
                size="icon-lg"
                variant="ghost"
                aria-pressed={review().comments.paneOpen()}
                data-testid="pptx-phone-comments"
                onClick={() => review().comments.togglePane()}
              >
                <ChatText class="size-6 shrink-0" />
              </Button>
            )}
          </Show>
          <Button
            aria-label="More commands"
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-more"
            onClick={() =>
              openRibbon(
                props.tabs.some((t) => t.id === props.activeTab)
                  ? props.activeTab
                  : 'home'
              )
            }
          >
            <DotsThree class="size-6 shrink-0" />
          </Button>
        </OfficePhoneBar>
      </Show>
      <Show when={sheet() === 'ribbon'}>
        <CommandSheet layout={props} onClose={() => setSheet(null)} />
      </Show>
      <Show when={sheet() === 'file'}>
        <FileSheet layout={props} onClose={() => setSheet(null)} />
      </Show>
    </>
  );
}

// A phone opens a deck to view it, as PowerPoint and Google Slides do; Edit
// turns editing on.
PhoneEditorLayout.opensToView = true;
