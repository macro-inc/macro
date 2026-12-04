/**
 * The editor on a phone, as PowerPoint and Google Slides lay it out: a top
 * bar (Undo, Redo, the slide's place, Present), the slide at full width, the
 * filmstrip under it, and a bottom toolbar whose buttons open the Format
 * pane or a sheet of ribbon commands. Notes, the status bar and the slide
 * sorter stay on larger screens.
 */

import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowClockwise from '@icon/system/regular/arrow-clockwise.svg';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ChatText from '@icon/system/regular/chat-text.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Play from '@icon/system/regular/play.svg';
import Plus from '@icon/system/regular/plus.svg';
import Presentation from '@icon/system/regular/presentation.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import { Button } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import type { EditorLayoutProps } from '../../components/editor-layout';
import { RibbonProvider, type RibbonTab } from '../../components/ribbon/ribbon';

/** A ribbon tab's commands in a bottom sheet, with the other tabs as chips. */
function RibbonSheet(props: {
  layout: EditorLayoutProps;
  initial: string;
  onClose: () => void;
}) {
  const [tab, setTab] = createSignal(props.initial);
  const current = (): RibbonTab | undefined =>
    props.layout.tabs.find((t) => t.id === tab()) ?? props.layout.tabs[0];
  return (
    <MobileDrawer
      open
      onOpenChange={(open) => !open && props.onClose()}
      restoreFocus
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Content
          opaque
          aria-label="Commands"
          data-testid="pptx-phone-ribbon"
          maxHeight={60}
          targetHeight={45}
        >
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.Title class="sr-only">Commands</MobileDrawer.Title>
          <div
            class="flex shrink-0 gap-1.5 overflow-x-auto px-3 pb-2"
            role="tablist"
            aria-label="Ribbon"
          >
            <For each={props.layout.tabs}>
              {(t) => (
                <Button
                  size="sm"
                  variant={current()?.id === t.id ? 'primary' : 'secondary'}
                  role="tab"
                  aria-selected={current()?.id === t.id}
                  data-testid={`pptx-phone-tab-${t.id}`}
                  onClick={() => setTab(t.id)}
                >
                  {t.label}
                </Button>
              )}
            </For>
          </div>
          <MobileDrawer.ScrollBody>
            <RibbonProvider env={props.layout.env}>
              <div
                role="toolbar"
                aria-label={current()?.label}
                class="flex flex-wrap items-center gap-x-1 gap-y-2 px-2 pb-3"
              >
                <Show when={current()?.id} keyed>
                  {(_id) => current()?.content()}
                </Show>
              </div>
            </RibbonProvider>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

export function PhoneEditorLayout(props: EditorLayoutProps) {
  const env = props.env;
  const [sheet, setSheet] = createSignal<string | null>(null);
  const slideLabel = () => {
    const deck = env.deck();
    const slide = env.slide();
    if (!deck || !slide) return '';
    return `${slide.index + 1} / ${deck.slides.length}`;
  };
  return (
    <>
      <div
        class="flex h-12 shrink-0 items-center gap-1 border-edge-muted border-b bg-panel px-2"
        data-testid="pptx-phone-top-bar"
      >
        <Show when={!props.readonly}>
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
      </div>
      <div class="relative flex min-h-0 flex-1">
        {props.stage}
        {props.panes}
      </div>
      {props.strip}
      <Show when={!props.readonly}>
        <div
          role="toolbar"
          aria-label="Edit"
          class="flex h-14 shrink-0 items-center justify-around border-edge-muted border-t bg-panel px-2 pb-[var(--safe-bottom,0px)]"
          data-testid="pptx-phone-toolbar"
        >
          <Button
            aria-label="Format"
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-format"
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
            onClick={() => setSheet('insert')}
          >
            <Plus class="size-6 shrink-0" />
          </Button>
          <Button
            aria-label="New slide"
            size="icon-lg"
            variant="ghost"
            data-testid="pptx-phone-new-slide"
            onClick={() =>
              fireAndForget(env.commands.addSlide(), 'pptx-editor')
            }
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
            onClick={() => setSheet('home')}
          >
            <DotsThree class="size-6 shrink-0" />
          </Button>
        </div>
      </Show>
      <Show when={sheet()} keyed>
        {(initial) => (
          <RibbonSheet
            layout={props}
            initial={initial}
            onClose={() => setSheet(null)}
          />
        )}
      </Show>
    </>
  );
}
