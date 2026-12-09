import { beginInteraction } from '@app/observability/flow';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import type { HotkeyRegistrationOptions } from '@core/hotkey/types';
import { fireAndForget } from '@core/util/fireAndForget';
import Undo from '@icon/system/regular/arrow-u-up-left.svg';
import Redo from '@icon/system/regular/arrow-u-up-right.svg';
import {
  ARTIFACT_HTML_MAX_LENGTH,
  type ArtifactContent,
  type GraphicsEditor,
  setArtifactCommand,
} from '@macro-inc/graphics';
import { Button } from '@ui';
import { createMemo, createSignal, onCleanup, onMount, Show } from 'solid-js';
import {
  ArtifactSourceField,
  ElementProperties,
} from '../components/element-properties';
import { useArtifactLibrary } from '../context/artifact-library';
import { staticImageReference } from '../core/artifact-document';
import {
  type PickedElement,
  sourceEditMessage,
} from '../core/artifact-source-edit';
import { sourceColors, stylesheetFontFamilies } from '../core/element-style';
import {
  createArtifactEditing,
  type ElementTarget,
} from '../primitives/create-artifact-editing';
import { ArtifactStage } from './artifact-stage';

/**
 * One artifact of the canvas opened over it to change its contents: pick an
 * element on it, retype text, and set its properties on the right. Each change
 * is an undoable change to the canvas.
 */
export function ArtifactEditor(props: {
  editor: GraphicsEditor;
  id: string;
  onClose: () => void;
  onRefused?: (message: string) => void;
}) {
  const editor = props.editor;
  const artifacts = useArtifactLibrary();
  const [document_, setDocument] = createSignal(editor.document);
  onCleanup(editor.subscribeDocument(setDocument));
  const [history, setHistory] = createSignal(editor.getSession());
  onCleanup(editor.subscribeSession(setHistory));
  let root!: HTMLDivElement;
  let imageInput: HTMLInputElement | undefined;

  const item = createMemo(() => {
    const found = document_().items[props.id];
    return found?.type === 'artifact' ? found : undefined;
  });

  const change = (id: string, content: ArtifactContent) => {
    const selected = editor.getSession().selectedIds;
    editor.execute(setArtifactCommand, { id, content });
    editor.selectMany(selected);
  };

  const editing = createArtifactEditing({
    item,
    change,
    undo: editor.undo,
    redo: editor.redo,
    onRefused: (error) => props.onRefused?.(sourceEditMessage(error)),
    onKey: (key) => {
      if (key.key !== 'Escape') return;
      if (editing.picked()) editing.pick(undefined);
      else props.onClose();
    },
  });

  const styles = () => Object.values(artifacts.library().styles).join('\n');
  const fonts = createMemo(() =>
    stylesheetFontFamilies(`${styles()}\n${item()?.geometry.html ?? ''}`)
  );
  const colors = createMemo(() =>
    sourceColors(`${styles()}\n${item()?.geometry.html ?? ''}`)
  );

  // The image a replacement goes to, held from the moment it was asked for.
  let replacing: ElementTarget | undefined;
  const replaceImage = async (file: File, target: ElementTarget) => {
    const upload = artifacts.images?.upload;
    if (!upload) return;
    const interaction = beginInteraction('canvas.artifact.replace_image');
    try {
      const id = await upload(file);
      interaction.span.setAttr('image.uploaded', !!id);
      if (!id) {
        props.onRefused?.('The image could not be uploaded.');
        return;
      }
      const placed = editing.setAttributeAt(
        target,
        'src',
        staticImageReference(id)
      );
      interaction.span.setAttr('image.placed', placed);
      if (placed === 'moved')
        props.onRefused?.(
          'The image was not replaced: it changed while uploading.'
        );
    } finally {
      interaction.end();
    }
  };

  onMount(() => root.focus({ preventScroll: true }));

  // Its own scope, cut off from the canvas behind it: Delete here must not
  // delete the canvas's selection.
  const [attachScope, scopeId] = useHotkeyDOMScope(
    'canvas-artifact-editor',
    true
  );
  const hotkey = (
    keys: HotkeyRegistrationOptions['hotkey'],
    description: string,
    action: () => boolean | void
  ) =>
    registerHotkey({
      scopeId,
      hotkey: keys,
      description,
      keyDownHandler: () => action() !== false,
    });
  hotkey('cmd+z', 'Undo', editor.undo);
  hotkey(['shift+cmd+z', 'cmd+y'], 'Redo', editor.redo);
  hotkey(['delete', 'backspace'], 'Delete element', editing.remove);
  hotkey('cmd+d', 'Duplicate element', editing.duplicate);

  return (
    <Show when={item()} fallback={<CloseWhenGone onGone={props.onClose} />}>
      {(current) => (
        <div
          ref={(element) => {
            root = element;
            attachScope(element);
          }}
          tabIndex={-1}
          class="absolute inset-0 z-40 flex flex-col bg-panel outline-none"
          role="dialog"
          aria-label={`Edit ${current().geometry.title || 'artifact'}`}
          data-canvas-artifact-editor={props.id}
          onKeyDown={(event) => {
            if (event.key !== 'Escape' || event.defaultPrevented) return;
            event.preventDefault();
            event.stopPropagation();
            if (editing.picked()) editing.pick(undefined);
            else props.onClose();
          }}
        >
          <header class="flex h-12 shrink-0 items-center gap-2 border-b border-edge-muted px-3">
            <span class="min-w-0 truncate text-sm font-medium">
              {current().geometry.title || 'Artifact'}
            </span>
            <span class="text-xs tabular-nums text-ink-muted">
              {current().geometry.designWidth} ×{' '}
              {current().geometry.designHeight}
            </span>
            <div class="flex-1" />
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Undo"
              tooltip="Undo"
              disabled={!history().canUndo}
              onClick={() => editor.undo()}
            >
              <Undo class="size-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Redo"
              tooltip="Redo"
              disabled={!history().canRedo}
              onClick={() => editor.redo()}
            >
              <Redo class="size-4" />
            </Button>
            <Button variant="primary" size="sm" onClick={props.onClose}>
              Done
            </Button>
          </header>
          <div class="flex min-h-0 flex-1">
            <div class="flex min-w-0 flex-1 flex-col bg-page">
              <ArtifactStage item={current()} editing={editing} />
            </div>
            <aside
              class="w-64 shrink-0 overflow-y-auto overscroll-contain border-l border-edge-muted bg-surface [scrollbar-gutter:stable]"
              aria-label="Properties"
            >
              <Show when={artifacts.images}>
                <input
                  ref={imageInput}
                  type="file"
                  accept="image/*"
                  hidden
                  aria-hidden="true"
                  onChange={(event) => {
                    const file = event.currentTarget.files?.[0];
                    const target = replacing;
                    replacing = undefined;
                    event.currentTarget.value = '';
                    if (file && target)
                      fireAndForget(
                        replaceImage(file, editing.start(target)),
                        'canvas-artifact-editor'
                      );
                  }}
                />
              </Show>
              <Show
                when={editing.picked()}
                fallback={
                  <p class="px-3 py-3 text-xs text-ink-muted">
                    Click anything on the artboard to change it. Double-click
                    text to retype it.
                  </p>
                }
              >
                {(picked) => {
                  // The panel can update once more before it goes, as when
                  // the slide changes: it keeps the element it last showed.
                  const shown = createMemo<PickedElement>(
                    (last) => editing.picked() ?? last,
                    picked()
                  );
                  return (
                    <ElementProperties
                      picked={shown()}
                      source={editing.source()}
                      fonts={fonts()}
                      colors={colors()}
                      onStyle={editing.setStyle}
                      onAttribute={editing.setAttribute}
                      onRetag={editing.retag}
                      onDuplicate={editing.duplicate}
                      onRemove={editing.remove}
                      onReplaceImage={
                        artifacts.images
                          ? () => {
                              // An image its source does not hold, such as
                              // one a script drew, has nothing to replace.
                              const target = editing.target();
                              if (!target) {
                                props.onRefused?.(
                                  sourceEditMessage({ kind: 'not-found' })
                                );
                                return;
                              }
                              replacing = target;
                              imageInput?.click();
                            }
                          : undefined
                      }
                    />
                  );
                }}
              </Show>
              <ArtifactSourceField
                label="HTML"
                html={current().geometry.html}
                maxLength={ARTIFACT_HTML_MAX_LENGTH}
                onChange={editing.replaceSource}
              />
            </aside>
          </div>
        </div>
      )}
    </Show>
  );
}

/** Closes the editor once its artifact is gone: deleted here or by a peer. */
function CloseWhenGone(props: { onGone: () => void }) {
  onMount(props.onGone);
  return null;
}
