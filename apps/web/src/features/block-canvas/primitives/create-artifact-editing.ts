import { deepEqual } from '@core/util/compareUtils';
import {
  ARTIFACT_HTML_MAX_LENGTH,
  type ArtifactContent,
  type ArtifactItem,
} from '@macro-inc/graphics';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { artifactKind, usesArtifactLibrary } from '../core/artifact-document';
import {
  appendToArtifact,
  type ElementEdit,
  type ElementPath,
  editArtifactElement,
  type PickedElement,
  readPickedElement,
  type SourceEditError,
  showsSourceContent,
  sourceContent,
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

/** An element held by its artifact and place, for a change that ends later. */
export interface ElementTarget {
  id: string;
  path: ElementPath;
  tag: string;
  /** The elements around it on the way to it, as its source has them. */
  shape: string;
  /** Its attributes, as its source writes them when it is held. */
  attributes: Readonly<Record<string, string>>;
  /** Which change to it this is, counted as they start (`start`). */
  order?: number;
}

/** How a change to a held element ended. */
export type HeldChange =
  | 'placed'
  /** Another element is in its place, or it is gone. */
  | 'moved'
  /** A change to the same element started after it. */
  | 'superseded'
  /** The source refused it, and the person was told why. */
  | 'refused';

const heldKey = (target: ElementTarget) =>
  `${target.id}:${target.path.join('.')}`;

/**
 * What tells an element from its neighbours: its attributes, but those the
 * person may change while it is held (its style and description) and the
 * one being written.
 */
const identity = (
  attributes: Readonly<Record<string, string>>,
  written: string
) =>
  Object.fromEntries(
    Object.entries(attributes).filter(
      ([name]) => name !== 'style' && name !== 'alt' && name !== written
    )
  );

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
  // Source the frame produced itself, which it already shows.
  let produced: string | undefined;
  // A change the frame showed that the source refused: the frame loads again.
  const [reloads, setReloads] = createSignal(0);

  const picked = () => {
    const state = pickedIn();
    return state && state.id === options.item()?.id ? state.element : undefined;
  };
  const setPicked = (element: PickedElement | undefined) => {
    const id = options.item()?.id;
    setPickedIn(element && id ? { id, element } : undefined);
  };
  const typing = () => !!typingIn() && typingIn() === options.item()?.id;
  // The latest change started on each held element, so one that started
  // earlier but ends later does not undo it.
  let started = 0;
  const latest = new Map<string, number>();

  /**
   * What is edited, or nothing for a page that uses shared components, whose
   * elements the frame shows in places its source does not hold them.
   */
  const kind = createMemo(() => {
    const html = options.item()?.geometry.html;
    if (html === undefined) return undefined;
    const found = artifactKind(html);
    return found === 'page' && usesArtifactLibrary(html) ? undefined : found;
  });

  /**
   * Whether the artifact's source is a change the frame made itself, which it
   * already shows, so it need not load it. Any other change, an undo of that
   * one included, loads.
   */
  const inPlace = createMemo(() => {
    const html = options.item()?.geometry.html;
    if (html !== undefined && html === produced) return true;
    produced = undefined;
    return false;
  });

  function refuse(error: SourceEditError, adopt: boolean) {
    options.onRefused?.(error);
    if (adopt) setReloads((count) => count + 1);
  }

  const source = createMemo(() => {
    const item = options.item();
    const element = picked();
    const artifact = kind();
    if (!item || !element || !artifact) return undefined;
    return sourceElement(item.geometry.html, artifact, element.path);
  });

  /**
   * `adopt` when the frame already shows the change; `kept` when what it
   * shows is also what the source now reads as, so it need not load again.
   */
  function write(
    item: ArtifactItem,
    html: string,
    adopt: boolean,
    kept = adopt
  ) {
    if (html === item.geometry.html) return true;
    if (html.length > ARTIFACT_HTML_MAX_LENGTH) {
      refuse({ kind: 'too-large' }, adopt);
      return false;
    }
    if (kept) produced = html;
    options.change(item.id, { html });
    return true;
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
      refuse(result.error, adopt);
      return false;
    }
    // Typed markup can read back otherwise than the frame shows it (a block
    // typed into a paragraph closes the paragraph), so the frame loads again.
    const kept =
      adopt &&
      (edit.kind !== 'content' ||
        showsSourceContent(
          edit.html,
          sourceContent(result.value, artifact, path) ?? '',
          artifact
        ));
    return write(item, result.value, adopt, kept);
  }

  /**
   * Whether the source still holds an element of the picked tag where the
   * frame found it. The frame names each element by where the source had it
   * when the frame loaded, so an element a page's scripts add or move is not
   * taken for another; this catches a page whose source has changed since.
   * `adopt` when the frame already shows the edit, which it then loads again.
   */
  function stillThere(
    element: Pick<PickedElement, 'path' | 'tag'>,
    adopt = false
  ) {
    const item = options.item();
    const artifact = kind();
    if (artifact !== 'page') return true;
    if (
      item &&
      sourceElement(item.geometry.html, artifact, element.path)?.tag ===
        element.tag
    )
      return true;
    refuse({ kind: 'not-found' }, adopt);
    return false;
  }

  /**
   * Whether retyped text holds nothing but the source's words and the
   * person's typing. A page's scripts can write other words into an element,
   * put a copy of it with other words in its place, or change it while the
   * person types (the frame reports that as `scripted`); retyping would write
   * the script's words into the source. Content naming an uploaded image,
   * which the frame shows by its address, is refused too: retyping it would
   * write that address in place of the image's id. A component's frame is
   * drawn from its holes, never its source as written, and is not checked.
   */
  function showsSource(
    element: Pick<PickedElement, 'path'>,
    content: Record<string, unknown>
  ) {
    const item = options.item();
    const artifact = kind();
    if (!item || !artifact || artifact === 'component') return true;
    const written = sourceContent(item.geometry.html, artifact, element.path);
    // Nothing there: writing it reports that.
    if (written === undefined) return true;
    const { before, scripted } = content;
    if (
      scripted === false &&
      typeof before === 'string' &&
      showsSourceContent(before, written, artifact)
    )
      return true;
    refuse({ kind: 'scripted' }, true);
    return false;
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
    if (!element || element.imported || !stillThere(element)) return;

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
    if (!stillThere(element)) return true;

    if (commit({ kind: 'remove' }, element.path, false)) setPicked(undefined);
    return true;
  }

  function duplicate() {
    const element = picked();
    if (!element || !element.path.length) return false;
    if (!stillThere(element)) return true;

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
      if (
        element &&
        typeof html === 'string' &&
        stillThere(element, true) &&
        showsSource(element, message.content)
      )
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
    inPlace,
    reloads,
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
      if (element && stillThere(element))
        commit({ kind: 'attribute', name, value }, element.path, false);
    },
    /**
     * The picked element, held for a change that finishes later (an upload):
     * the person may pick something else, or turn the slide, meanwhile.
     */
    target(): ElementTarget | undefined {
      const id = options.item()?.id;
      const element = picked();
      const held = source();
      return id && element && held && !element.imported
        ? {
            id,
            path: element.path,
            tag: element.tag,
            shape: held.shape,
            attributes: held.attributes,
          }
        : undefined;
    },
    /** A held element's change has started: a later one on it wins. */
    start(target: ElementTarget): ElementTarget {
      started += 1;
      latest.set(heldKey(target), started);
      return { ...target, order: started };
    },
    /**
     * An attribute on a held element, unless it is no longer there: its
     * artifact is not the one open, or another element took its place, such
     * as the next one after it was deleted. A new style or description, or
     * another value for the same attribute, meanwhile keeps it.
     */
    setAttributeAt(
      target: ElementTarget,
      name: string,
      value: string | null
    ): HeldChange {
      if (
        target.order !== undefined &&
        latest.get(heldKey(target)) !== target.order
      )
        return 'superseded';
      const item = options.item();
      const artifact = kind();
      if (!item || !artifact || item.id !== target.id) return 'moved';
      const now = sourceElement(item.geometry.html, artifact, target.path);
      if (
        now?.tag !== target.tag ||
        now.shape !== target.shape ||
        !deepEqual(
          identity(now.attributes, name),
          identity(target.attributes, name)
        )
      )
        return 'moved';
      return commit({ kind: 'attribute', name, value }, target.path, false)
        ? 'placed'
        : 'refused';
    },
    retag(tag: string) {
      const element = picked();
      if (!element || !element.path.length || element.tag === tag) return;
      if (!stillThere(element)) return;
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
      if (!write(item, result.value.html, false)) return;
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
