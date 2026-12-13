import { t } from '@app/lib/i18n';
import {
  FloatingToolbar,
  FloatingToolbarSurface,
} from '@block-md/component/FloatingToolbar';
import NewTab from '@icon/system/regular/arrow-square-out.svg';
import ArrowsOut from '@icon/system/regular/arrows-out-simple.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import CropIcon from '@icon/system/regular/crop.svg';
import ThreeDots from '@icon/system/regular/dots-three.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import FrameCorners from '@icon/system/regular/frame-corners.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import TextAa from '@icon/system/regular/text-aa.svg';
import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { IMAGE_ALT_MAX_LENGTH } from '@macro-inc/lexical-core';
import {
  createElementSize,
  createWindowSize,
} from '@solid-primitives/resize-observer';
import { Dropdown, Hotkey, Input } from '@ui';
import { Toolbar } from '@ui/components/Toolbar';
import type { NodeKey } from 'lexical';
import {
  type Component,
  createSignal,
  For,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { ImageCommentActions } from './ImageCommentActions';
import type { ImagePlacement } from './imageLayout';

/** Width presets of the Set size menu, as fractions of the column. */
const SIZE_PRESETS = [
  { fraction: 0.25, label: () => t('markdownImage.sizeSmall'), percent: 25 },
  { fraction: 0.5, label: () => t('markdownImage.sizeMedium'), percent: 50 },
  { fraction: 0.75, label: () => t('markdownImage.sizeLarge'), percent: 75 },
  { fraction: 1, label: () => t('markdownImage.sizeFull') },
];

/** The alignment buttons, with the text toolbar's alignment glyphs. */
const ALIGNMENTS: {
  value: ImagePlacement;
  label: () => string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
}[] = [
  {
    value: 'left',
    label: () => t('markdownImage.alignLeft'),
    icon: AlignLeft,
  },
  {
    value: 'center',
    label: () => t('markdownImage.alignCenter'),
    icon: AlignCenter,
  },
  {
    value: 'right',
    label: () => t('markdownImage.alignRight'),
    icon: AlignRight,
  },
];

/** What the toolbar can do. An omitted action hides its control. */
export type ImageToolbarActions = {
  align?: (placement: ImagePlacement) => void;
  startCrop?: () => void;
  applyCrop: () => void;
  cancelCrop: () => void;
  resetCrop?: () => void;
  viewLarger?: () => void;
  copyImage?: () => Promise<boolean>;
  download?: () => Promise<void>;
  copyLink?: () => Promise<boolean>;
  openOriginal?: () => void;
  setSize?: (fraction: number) => void;
  saveAlt?: (alt: string) => void;
  delete?: () => void;
};

export type ImageToolbarProps = {
  /** Element the toolbar sits above: the top edge of the image. */
  anchor: HTMLElement;
  column?: Element;
  nodeKey: NodeKey;
  canEdit: boolean;
  placement: ImagePlacement;
  cropping: boolean;
  alt: string;
  actions: ImageToolbarActions;
  /** The toolbar element, for moving keyboard focus into it. */
  ref?: (element: HTMLDivElement) => void;
  /** Escape pressed inside the toolbar or its popovers. */
  onEscape: () => void;
  /** A menu or popover of the toolbar opened or closed. */
  onPopupOpenChange: (open: boolean) => void;
  /** The pointer entered or left the toolbar. */
  onHoverChange?: (hover: boolean) => void;
};

/**
 * The toolbar above a selected image: comment slot, alignment, crop, alt
 * text and an overflow menu, as icon buttons like the text toolbar's. While
 * cropping it offers only Apply and Cancel; while editing alt text it holds
 * the alt text field.
 */
export function ImageToolbar(props: ImageToolbarProps) {
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [altOpen, setAltOpen] = createSignal(false);

  const changeMenuOpen = (open: boolean) => {
    setMenuOpen(open);
    props.onPopupOpenChange(open || altOpen());
  };
  const changeAltOpen = (open: boolean) => {
    setAltOpen(open);
    props.onPopupOpenChange(open || menuOpen());
  };
  let toolbarElement: HTMLDivElement | undefined;
  // Focus goes back to the Alt text button when the field closes instead of
  // falling to the page. Saving re-renders the image, toolbar included, so
  // the button is looked up again by its image, in this editor's portal
  // scope.
  const closeAlt = () => {
    const scope = toolbarElement?.closest('.portal-scope') ?? document;
    const nodeKey = props.nodeKey;
    changeAltOpen(false);
    requestAnimationFrame(() =>
      scope
        .querySelector<HTMLButtonElement>(
          `[data-image-alt-button="${CSS.escape(nodeKey)}"]`
        )
        ?.focus()
    );
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    props.onEscape();
  };

  return (
    <FloatingToolbar anchor={props.anchor} column={props.column}>
      <FloatingToolbarSurface
        ref={(element: HTMLDivElement) => {
          toolbarElement = element;
          props.ref?.(element);
        }}
        aria-label={t('markdownImage.toolbarLabel')}
        data-image-toolbar
        // Editor shells that swallow clicks and keys let these through.
        data-lexical-interactive
        // Keep the editor's selection on the image while pressing buttons.
        onMouseDown={(e) => {
          if (e.target instanceof HTMLInputElement) return;
          e.preventDefault();
        }}
        on:keydown={onKeyDown}
        onMouseEnter={() => props.onHoverChange?.(true)}
        onMouseLeave={() => props.onHoverChange?.(false)}
      >
        <Switch>
          <Match when={props.cropping}>
            <Toolbar.Group>
              <Toolbar.Button onClick={() => props.actions.cancelCrop()}>
                {t('markdownImage.cancelCrop')}
              </Toolbar.Button>
              <Toolbar.Button
                variant="primary"
                onClick={() => props.actions.applyCrop()}
              >
                {t('markdownImage.applyCrop')}
                <Hotkey shortcut="enter" theme="current" />
              </Toolbar.Button>
            </Toolbar.Group>
          </Match>
          <Match when={altOpen() && props.actions.saveAlt}>
            {(saveAlt) => (
              <ImageAltField
                alt={props.alt}
                column={props.column}
                onSave={(alt) => {
                  saveAlt()(alt);
                  closeAlt();
                }}
                onCancel={closeAlt}
              />
            )}
          </Match>
          <Match when>
            <ImageCommentActions
              nodeKey={props.nodeKey}
              canEdit={props.canEdit}
            />
            <Show when={props.actions.align}>
              {(align) => (
                <>
                  <Toolbar.Group>
                    <For each={ALIGNMENTS}>
                      {(alignment) => (
                        <Toolbar.Button
                          size="icon-sm"
                          aria-pressed={props.placement === alignment.value}
                          aria-label={alignment.label()}
                          tooltip={alignment.label()}
                          onClick={() => align()(alignment.value)}
                        >
                          <alignment.icon class="size-4 shrink-0 pointer-events-none" />
                        </Toolbar.Button>
                      )}
                    </For>
                  </Toolbar.Group>
                  <Toolbar.Divider />
                </>
              )}
            </Show>
            <Toolbar.Group>
              <Show when={props.actions.startCrop}>
                {(startCrop) => (
                  <Toolbar.Button
                    size="icon-sm"
                    aria-label={t('markdownImage.crop')}
                    tooltip={t('markdownImage.crop')}
                    onClick={() => startCrop()()}
                  >
                    <CropIcon class="size-4 shrink-0 pointer-events-none" />
                  </Toolbar.Button>
                )}
              </Show>
              <Show when={props.actions.saveAlt}>
                <Toolbar.Button
                  data-image-alt-button={props.nodeKey}
                  size="icon-sm"
                  aria-label={t('markdownImage.altLabel')}
                  tooltip={t('markdownImage.altLabel')}
                  onClick={() => changeAltOpen(true)}
                >
                  <TextAa class="size-4 shrink-0 pointer-events-none" />
                </Toolbar.Button>
              </Show>
              <ImageOverflowMenu
                actions={props.actions}
                open={menuOpen()}
                onOpenChange={changeMenuOpen}
                onEditAlt={() => changeAltOpen(true)}
              />
            </Toolbar.Group>
          </Match>
        </Switch>
      </FloatingToolbarSurface>
    </FloatingToolbar>
  );
}

function ImageOverflowMenu(props: {
  actions: ImageToolbarActions;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onEditAlt: () => void;
}) {
  return (
    <Dropdown
      open={props.open}
      onOpenChange={props.onOpenChange}
      placement="bottom-end"
    >
      <Dropdown.Trigger
        as={Toolbar.Button}
        size="icon-sm"
        variant="ghost"
        aria-label={t('markdownImage.more')}
        tooltip={t('markdownImage.more')}
      >
        <ThreeDots class="size-4 shrink-0 pointer-events-none" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-[230px] max-w-80">
        <Dropdown.Group>
          <Show when={props.actions.viewLarger}>
            {(viewLarger) => (
              <Dropdown.Item onSelect={() => viewLarger()()}>
                <ArrowsOut class="size-4 shrink-0" />
                <span class="flex-1 truncate">
                  {t('markdownImage.viewLarger')}
                </span>
                <Hotkey shortcut="space" theme="subtle" />
              </Dropdown.Item>
            )}
          </Show>
          <Show when={props.actions.copyImage}>
            {(copyImage) => (
              <Dropdown.CopyItem
                icon={<ImageIcon class="size-4 shrink-0" />}
                onCopy={() => copyImage()()}
              >
                <span class="flex-1 truncate">
                  {t('markdownImage.copyImage')}
                </span>
              </Dropdown.CopyItem>
            )}
          </Show>
          <Show when={props.actions.download}>
            {(download) => (
              <Dropdown.Item onSelect={() => download()()}>
                <DownloadIcon class="size-4 shrink-0" />
                <span class="flex-1 truncate">
                  {t('markdownImage.download')}
                </span>
              </Dropdown.Item>
            )}
          </Show>
          <Show when={props.actions.copyLink}>
            {(copyLink) => (
              <Dropdown.CopyItem
                icon={<LinkIcon class="size-4 shrink-0" />}
                onCopy={() => copyLink()()}
              >
                <span class="flex-1 truncate">
                  {t('markdownImage.copyLink')}
                </span>
              </Dropdown.CopyItem>
            )}
          </Show>
          <Show when={props.actions.saveAlt}>
            <Dropdown.Item onSelect={props.onEditAlt}>
              <TextAa class="size-4 shrink-0" />
              <span class="flex-1 truncate">
                {t('markdownImage.editAltText')}
              </span>
            </Dropdown.Item>
          </Show>
          <Show when={props.actions.setSize}>
            {(setSize) => (
              <Dropdown.Sub>
                <Dropdown.SubTrigger>
                  <FrameCorners class="size-4 shrink-0" />
                  <span class="flex-1 truncate">
                    {t('markdownImage.setSize')}
                  </span>
                  <CaretRight class="size-3 shrink-0 text-ink-extra-muted" />
                </Dropdown.SubTrigger>
                <Dropdown.SubContent class="min-w-40 max-w-64">
                  <Dropdown.Group>
                    <For each={SIZE_PRESETS}>
                      {(preset) => (
                        <Dropdown.Item
                          onSelect={() => setSize()(preset.fraction)}
                        >
                          <span class="flex-1 truncate">{preset.label()}</span>
                          <Show when={preset.percent}>
                            {(percent) => (
                              <span class="text-ink-extra-muted tabular-nums">
                                {percent()}%
                              </span>
                            )}
                          </Show>
                        </Dropdown.Item>
                      )}
                    </For>
                  </Dropdown.Group>
                </Dropdown.SubContent>
              </Dropdown.Sub>
            )}
          </Show>
          <Show when={props.actions.openOriginal}>
            {(openOriginal) => (
              <Dropdown.Item onSelect={() => openOriginal()()}>
                <NewTab class="size-4 shrink-0" />
                <span class="flex-1 truncate">
                  {t('markdownImage.openOriginal')}
                </span>
              </Dropdown.Item>
            )}
          </Show>
          <Show when={props.actions.resetCrop}>
            {(resetCrop) => (
              <Dropdown.Item onSelect={() => resetCrop()()}>
                <CropIcon class="size-4 shrink-0" />
                <span class="flex-1 truncate">
                  {t('markdownImage.resetCrop')}
                </span>
              </Dropdown.Item>
            )}
          </Show>
        </Dropdown.Group>
        <Show when={props.actions.delete}>
          {(deleteImage) => (
            <>
              <Dropdown.Separator />
              <Dropdown.Group>
                <Dropdown.Item onSelect={() => deleteImage()()}>
                  <TrashIcon class="size-4 shrink-0 text-failure" />
                  <span class="flex-1 truncate text-failure-ink">
                    {t('markdownImage.deleteImage')}
                  </span>
                  <Hotkey shortcut="backspace" theme="subtle" />
                </Dropdown.Item>
              </Dropdown.Group>
            </>
          )}
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * The alt text field, in place of the toolbar's buttons (as crop mode swaps
 * them for Apply and Cancel), so the picture stays in view while it's
 * described: Enter saves, Escape cancels.
 */
function ImageAltField(props: {
  alt: string;
  /** The editor column the toolbar is clamped inside. */
  column?: Element;
  onSave: (alt: string) => void;
  onCancel: () => void;
}) {
  const [value, setValue] = createSignal(props.alt);
  const columnSize = createElementSize(() => props.column);
  const windowSize = createWindowSize();
  // 360px, or what the column (or the window, when narrower) leaves after
  // the toolbar's 8px margins and 4px padding on each side, so Save stays
  // in view.
  const width = () => {
    const column = (props.column && columnSize.width) || Infinity;
    return Math.min(360, Math.min(column, windowSize.width) - 24);
  };
  return (
    <form
      data-image-alt
      class="flex items-center gap-0.5"
      style={{ width: `${width()}px` }}
      onSubmit={(e) => {
        e.preventDefault();
        props.onSave(value());
      }}
      on:keydown={(e) => {
        if (e.key !== 'Escape') return;
        e.preventDefault();
        e.stopPropagation();
        props.onCancel();
      }}
    >
      <Input
        ref={(element: HTMLInputElement) => {
          // After the key or click that opened the field has finished: an
          // Enter that picked Edit alt text from the menu would otherwise
          // reach the field and submit it unchanged.
          requestAnimationFrame(() => element.focus());
        }}
        size="toolbar"
        class="min-w-0 flex-1"
        aria-label={t('markdownImage.altTextField')}
        placeholder={t('markdownImage.altTextPlaceholder')}
        maxLength={IMAGE_ALT_MAX_LENGTH}
        value={value()}
        onInput={(e) => setValue(e.currentTarget.value)}
      />
      <Toolbar.Button type="button" onClick={() => props.onCancel()}>
        {t('markdownImage.cancel')}
      </Toolbar.Button>
      <Toolbar.Button type="submit" variant="primary">
        {t('markdownImage.save')}
        <Hotkey shortcut="enter" theme="current" />
      </Toolbar.Button>
    </form>
  );
}
