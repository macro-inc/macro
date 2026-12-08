import {
  type Appearance,
  canLabel,
  children,
  type GraphicsCommand,
  type GraphicsEditor,
  inverse,
  type LabelShape,
  measureShapeLabel,
  multiply,
  type Point,
  type RichText,
  type ShapeItem,
  type ShapeLabel,
  setShapeLabelCommand,
  setTextCommand,
  shapeLabelText,
  shapeProjection,
  snapPoint,
  snapValue,
  sortKeysBetween,
  type TextGeometry,
  type TextMeasurer,
  textDefinition,
  translation,
  withShapeLabel,
  worldMatrix,
} from '@macro-inc/graphics';
import { createSignal, onCleanup } from 'solid-js';
import { initialAppearance } from '../core/defaults';
import {
  plainRichText,
  richTextPlainText,
  type TextAlign,
  validCanvasText,
  withRichTextAlign,
} from '../core/text-codec';
import type { CanvasInspectorPreview } from './create-inspector-preview';
export function createTextState(
  editor: GraphicsEditor,
  measure: TextMeasurer,
  appearance: () => Appearance
) {
  type TextDraft =
    | { kind: 'text'; item: ShapeItem<'text'> }
    | { kind: 'label'; item: LabelShape };
  const [editing, setEditing] = createSignal<TextDraft>();
  let original: string | undefined;
  let existing = false;
  const draft = () => {
    const current = editing();
    if (current?.kind === 'label' && current.item.type === 'connector') {
      const { item, transform } = shapeProjection(
        editor.document,
        current.item.id,
        { [current.item.id]: current.item }
      );
      if (item?.type !== 'connector') return;
      return shapeLabelText({
        ...item,
        transform: multiply(
          inverse(worldMatrix(editor.document, item.placement.parentId)),
          transform
        ),
      });
    }
    return current?.kind === 'label'
      ? shapeLabelText(current.item)
      : current?.item;
  };
  const isLabel = () => editing()?.kind === 'label';
  const [defaults, setDefaults] = createSignal<
    Pick<TextGeometry, 'fontSize' | 'fontFamily' | 'autoWidth'>
  >({ fontSize: 24, fontFamily: 'sans', autoWidth: true });
  let flush: (() => void) | undefined;
  // Keep a typing draft attached to the current pose and never resurrect a
  // remotely deleted item when the local editor later blurs or unmounts.
  onCleanup(
    editor.subscribeDocument(() => {
      const current = editing();
      if (!current || !existing) return;
      const item = editor.document.items[current.item.id];
      if (!item || item.type !== current.item.type) {
        setEditing(undefined);
        flush = undefined;
        return;
      }
      const pose = {
        placement: item.placement,
        transform: item.transform,
        appearance: item.appearance,
      };
      if (current.kind === 'text')
        setEditing({ ...current, item: { ...current.item, ...pose } });
      else setEditing({ ...current, item: { ...current.item, ...pose } });
    })
  );
  const resize = (geometry: TextGeometry) =>
    textDefinition.freezeGeometry({ ...geometry, ...measure(geometry) });
  function update(patch: Partial<TextGeometry>) {
    if (patch.content !== undefined && !validCanvasText(patch.content))
      throw new Error('Invalid canvas text');
    setEditing((current) => {
      if (!current) return;
      if (current.kind === 'text')
        return {
          ...current,
          item: {
            ...current.item,
            geometry: resize({ ...current.item.geometry, ...patch }),
          },
        };
      const item = current.item,
        before = item.geometry.label!;
      const label = measureShapeLabel(
        item,
        {
          ...before,
          content: patch.content ?? before.content,
          fontSize: patch.fontSize ?? before.fontSize,
          fontFamily: patch.fontFamily ?? before.fontFamily,
        },
        measure
      );
      return {
        ...current,
        item: withShapeLabel(item, label),
      };
    });
  }
  function finish() {
    flush?.();
    const current = editing();
    setEditing(undefined);
    flush = undefined;
    const value =
      current?.kind === 'text'
        ? current.item.geometry
        : current?.item.geometry.label;
    if (existing && JSON.stringify(value) === original) return;
    if (current?.kind === 'text') {
      if (richTextPlainText(current.item.geometry.content).trim())
        editor.execute(setTextCommand, current.item);
      else if (editor.document.items[current.item.id]?.type === 'text') {
        editor.select(current.item.id);
        editor.deleteSelection();
      }
    } else if (current) {
      const label = current.item.geometry.label;
      editor.execute(setShapeLabelCommand, {
        id: current.item.id,
        label:
          label && richTextPlainText(label.content).trim() ? label : undefined,
      });
    }
  }
  function createItem(
    point: Point,
    width: number | undefined,
    content: RichText
  ): ShapeItem<'text'> {
    point = snapPoint(point, editor.getSnapUnit());
    if (width !== undefined) width = snapValue(width, editor.getSnapUnit());
    const document = editor.document,
      ids = children(document),
      last = document.items[ids[ids.length - 1]!];
    return {
      id: crypto.randomUUID(),
      type: 'text',
      placement: {
        parentId: document.rootId,
        sortKey: sortKeysBetween(
          last && last.type !== 'surface' ? last.placement.sortKey : null,
          null,
          1
        )[0]!,
      },
      transform: translation(point.x, point.y),
      appearance: { ...appearance(), fill: 'transparent' },
      geometry: resize({
        content,
        ...defaults(),
        autoWidth: width === undefined ? defaults().autoWidth : false,
        width: Math.max(40, width ?? 320),
        height: 32,
      }),
    };
  }
  /**
   * A measured heading that is not in the document yet, for batch inserts:
   * in the canvas's own ink and sans type, not the style chosen last.
   */
  function heading(content: RichText, fontSize: number) {
    const { id, type, geometry } = createItem(
      { x: 0, y: 0 },
      undefined,
      content
    );
    return {
      id,
      type,
      appearance: { ...initialAppearance, fill: 'transparent' },
      geometry: resize({
        ...geometry,
        fontSize,
        fontFamily: 'sans',
        autoWidth: true,
      }),
    };
  }
  /** Text measured as the label of a box `width` wide, which it wraps in. */
  function boxLabel(
    width: number,
    content: RichText,
    fontSize: number
  ): ShapeLabel {
    const box: ShapeItem<'rectangle'> = {
      id: '',
      type: 'rectangle',
      placement: { parentId: editor.document.rootId, sortKey: '' },
      transform: translation(0, 0),
      appearance: appearance(),
      geometry: { width, height: 1 },
    };
    return measureShapeLabel(
      box,
      { content, fontSize, fontFamily: 'sans', height: fontSize * 1.35 },
      measure
    );
  }
  function begin(point: Point, width?: number) {
    finish();
    editor.select();
    existing = false;
    original = undefined;
    setEditing({
      kind: 'text',
      item: createItem(point, width, plainRichText()),
    });
  }
  function insert(content: RichText, point: Point, width = 400) {
    if (!validCanvasText(content)) throw new Error('Invalid canvas text');
    finish();
    if (!richTextPlainText(content).trim()) return;
    editor.execute(setTextCommand, createItem(point, width, content));
  }
  function edit(id: string) {
    if (draft()?.id === id) return;
    finish();
    const item = editor.document.items[id];
    if (item?.type !== 'text' && !canLabel(item)) return;
    const content =
      item.type === 'text'
        ? item.geometry.content
        : item.geometry.label?.content;
    if (content !== undefined && !validCanvasText(content)) return;
    editor.select(id);
    existing = true;
    original = JSON.stringify(
      item.type === 'text' ? item.geometry : item.geometry.label
    );
    if (item.type === 'text') setEditing({ kind: 'text', item });
    else {
      const content = plainRichText('', 'center');
      const label =
        item.geometry.label ??
        measureShapeLabel(
          item,
          {
            content,
            fontSize: defaults().fontSize,
            fontFamily: defaults().fontFamily,
            height: defaults().fontSize * 1.35,
          },
          measure
        );
      setEditing({
        kind: 'label',
        item: withShapeLabel(item, label),
      });
    }
  }
  type TypographyPatch = Partial<
    Pick<TextGeometry, 'fontSize' | 'fontFamily' | 'autoWidth'>
  > & {
    /** Aligns every block of the text, which keeps alignment per block. */
    align?: TextAlign;
  };
  const typographyCommand: GraphicsCommand<TypographyPatch> = {
    id: 'canvas.typography',
    apply(context, { align, ...patch }) {
      if (context.selection.length !== 1) return { document: context.document };
      const item = context.document.items[context.selection[0]!];
      const aligned = (content: RichText) =>
        align ? withRichTextAlign(content, align) : content;
      if (item?.type === 'text')
        return setTextCommand.apply(context, {
          ...item,
          geometry: resize({
            ...item.geometry,
            ...patch,
            content: aligned(item.geometry.content),
          }),
        });
      if (canLabel(item) && item.geometry.label)
        return setShapeLabelCommand.apply(context, {
          id: item.id,
          label: measureShapeLabel(
            item,
            {
              ...item.geometry.label,
              content: aligned(item.geometry.label.content),
              fontSize: patch.fontSize ?? item.geometry.label.fontSize,
              fontFamily: patch.fontFamily ?? item.geometry.label.fontFamily,
            },
            measure
          ),
        });
      return { document: context.document };
    },
  };
  /**
   * Change the type of the text being written, else of the selected text.
   * Alignment applies to text that is not open in its editor, whose own
   * state would write over it.
   */
  function typography({ align, ...patch }: TypographyPatch) {
    setDefaults((value) => ({ ...value, ...patch }));
    if (draft()) {
      update(patch);
      return;
    }
    editor.execute(typographyCommand, { ...patch, align });
  }
  return {
    draft,
    isLabel,
    defaults,
    begin,
    insert,
    heading,
    boxLabel,
    edit,
    update,
    finish,
    typography,
    scrubFontSize(preview: CanvasInspectorPreview) {
      const original = editing();
      let last = original;
      return preview.begin(
        (context, fontSize) => {
          if (!original)
            return typographyCommand.apply(context, { fontSize }).document;
          update({ fontSize });
          last = editing();
        },
        (fontSize) => typography({ fontSize }),
        () => {
          if (original && editing() === last) setEditing(original);
        }
      );
    },
    setFlush: (next: (() => void) | undefined) => {
      flush = next;
    },
    change: (content: RichText) => update({ content }),
    cancel: () => {
      setEditing(undefined);
      flush = undefined;
    },
  };
}
export type CanvasTextState = ReturnType<typeof createTextState>;
