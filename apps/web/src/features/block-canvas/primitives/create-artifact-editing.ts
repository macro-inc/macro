import type { ArtifactContent, ArtifactItem } from '@macro-inc/graphics';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { artifactKind } from '../core/artifact-document';
import {
  appendToArtifact,
  type ElementEdit,
  type ElementPath,
  editArtifactElement,
  type PickedElement,
  readPickedElement,
  type SourceEditError,
  sourceElement,
} from '../core/artifact-source-edit';

type FrameCommand = Record<string, unknown>;

const NUDGE_KEYS: Record<string, { x: number; y: number }> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};

const isRecord = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === 'object';

/** What is picked, and in which artifact, so another artifact never shows it. */
interface Picked {
  id: string;
  element: PickedElement;
}

/**
 * Picking and changing the elements of one artifact at a time. The frame shows
 * each change at once; the change is then written to the artifact's source as
 * one undoable step, and the frame keeps what it shows instead of reloading.
 */
export function createArtifactEditing(options: {
  item: Accessor<ArtifactItem | undefined>;
  change: (id: string, content: ArtifactContent) => void;
  undo: () => void;
  redo: () => void;
  onRefused?: (error: SourceEditError) => void;
  /** A key the person pressed in the frame that editing does not use. */
  onKey?: (key: { key: string; meta: boolean; shift: boolean }) => void;
}) {
  const [pickedIn, setPickedIn] = createSignal<Picked>();
  const [typingIn, setTypingIn] = createSignal<string>();
  let send: (command: FrameCommand) => void = () => {};
  // Source the frame produced itself, so it need not load it again.
  let adopted: string | undefined;

  const picked = () => {
    const state = pickedIn();
    return state && state.id === options.item()?.id ? state.element : undefined;
  };
  const setPicked = (element: PickedElement | undefined) => {
    const id = options.item()?.id;
    setPickedIn(element && id ? { id, element } : undefined);
  };
  const typing = () => !!typingIn() && typingIn() === options.item()?.id;

  const kind = () => {
    const html = options.item()?.geometry.html;
    return html === undefined ? undefined : artifactKind(html);
  };

  /**
   * What the frame loads: the artifact's source, except a change the frame
   * made itself, which it already shows.
   */
  const frameHtml = createMemo<string | undefined>((previous) => {
    const html = options.item()?.geometry.html;
    if (previous !== undefined && html !== undefined && html === adopted)
      return previous;
    adopted = undefined;
    return html;
  });

  const source = createMemo(() => {
    const item = options.item();
    const element = picked();
    const artifact = kind();
    if (!item || !element || !artifact) return undefined;
    return sourceElement(item.geometry.html, artifact, element.path);
  });

  function write(item: ArtifactItem, html: string, adopt: boolean) {
    if (html === item.geometry.html) return;
    if (adopt) adopted = html;
    options.change(item.id, { html });
  }

  function commit(edit: ElementEdit, path: ElementPath, adopt: boolean) {
    const item = options.item();
    const artifact = kind();
    if (!item || !artifact) return false;

    const result = editArtifactElement(
      item.geometry.html,
      artifact,
      path,
      edit
    );
    if (result.isErr()) {
      options.onRefused?.(result.error);
      return false;
    }
    write(item, result.value, adopt);
    return true;
  }

  function pick(element: PickedElement | undefined) {
    setPicked(element);
    send({
      select: element
        ? { path: element.path, imported: element.imported }
        : null,
    });
  }

  function setStyle(property: string, value: string | null) {
    const element = picked();
    if (!element || element.imported) return;

    send({ style: { property, value } });
    commit({ kind: 'style', property, value }, element.path, true);
  }

  function nudge(delta: { x: number; y: number }, step: number) {
    const element = picked();
    if (!element || element.styles.position !== 'absolute') return false;

    const left = Number.parseFloat(element.styles.left ?? '') || 0;
    const top = Number.parseFloat(element.styles.top ?? '') || 0;
    if (delta.x) setStyle('left', `${Math.round(left + delta.x * step)}px`);
    if (delta.y) setStyle('top', `${Math.round(top + delta.y * step)}px`);
    return true;
  }

  function remove() {
    const element = picked();
    if (!element || !element.path.length) return false;

    if (commit({ kind: 'remove' }, element.path, false)) setPicked(undefined);
    return true;
  }

  function duplicate() {
    const element = picked();
    if (!element || !element.path.length) return false;

    if (!commit({ kind: 'duplicate' }, element.path, false)) return true;
    // The copy follows the original, and is what the person goes on with.
    const path = [...element.path];
    path[path.length - 1]! += 1;
    setPicked({ ...element, path });
    return true;
  }

  function onKey(key: Record<string, unknown>) {
    const name = typeof key.key === 'string' ? key.key : '';
    const meta = key.meta === true;
    const shift = key.shift === true;
    const lower = name.toLowerCase();

    if (meta && lower === 'z') return shift ? options.redo() : options.undo();
    if (meta && lower === 'y') return options.redo();
    if (meta && lower === 'd' && duplicate()) return;
    if ((name === 'Delete' || name === 'Backspace') && remove()) return;

    const delta = NUDGE_KEYS[name];
    if (delta && nudge(delta, shift ? 10 : 1)) return;

    options.onKey?.({ key: name, meta, shift });
  }

  /** Everything the editing script says passes through here. */
  function onEdit(message: Record<string, unknown>) {
    if ('select' in message) {
      setPicked(readPickedElement(message.select));
      if (message.select === null) setTypingIn(undefined);
    }

    if (typeof message.editingText === 'boolean')
      setTypingIn(message.editingText ? options.item()?.id : undefined);

    if (isRecord(message.content)) {
      const element = readPickedElement({
        ...message.content,
        rect: {},
        styles: {},
      });
      const html = message.content.html;
      if (element && typeof html === 'string')
        commit({ kind: 'content', html }, element.path, true);
    }

    if (isRecord(message.key)) onKey(message.key);

    // A reloaded frame has forgotten what was picked.
    if (message.ready === true) {
      const element = picked();
      if (element)
        send({ select: { path: element.path, imported: element.imported } });
    }
  }

  return {
    kind,
    frameHtml,
    picked,
    source,
    typing,
    onEdit,
    pick,
    setStyle,
    /** A style on an element other than the picked one: the frame reloads. */
    setStyleAt(path: ElementPath, property: string, value: string | null) {
      commit({ kind: 'style', property, value }, path, false);
    },
    setAttribute(name: string, value: string | null) {
      const element = picked();
      if (element)
        commit({ kind: 'attribute', name, value }, element.path, false);
    },
    retag(tag: string) {
      const element = picked();
      if (!element || !element.path.length || element.tag === tag) return;
      if (commit({ kind: 'tag', tag }, element.path, false))
        setPicked({ ...element, tag });
    },
    remove,
    duplicate,
    /** Add markup to the artifact and pick the first element it adds. */
    insert(markup: string) {
      const item = options.item();
      const artifact = kind();
      if (!item || !artifact) return;

      const result = appendToArtifact(item.geometry.html, artifact, markup);
      if (result.isErr()) {
        options.onRefused?.(result.error);
        return;
      }
      write(item, result.value.html, false);
      // The frame reloads with it, and picks it again once ready.
      setPicked({
        path: result.value.path,
        imported: false,
        tag: '',
        editable: false,
        rect: { x: 0, y: 0, width: 0, height: 0 },
        styles: {},
      });
    },
    /** The whole source, as the person wrote it. */
    replaceSource(html: string) {
      const item = options.item();
      if (item) write(item, html, false);
    },
    /** Bold, italic and the like, on the text being typed. */
    format: (command: string, value?: string) =>
      send({ format: command, value }),
    startTyping: () => send({ edit: true }),
    connect(sender: (command: FrameCommand) => void) {
      send = sender;
    },
  };
}
export type ArtifactEditing = ReturnType<typeof createArtifactEditing>;
