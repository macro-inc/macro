import type { GraphicsEditor } from '@macro-inc/graphics';
import { createMemo, createSignal, onCleanup } from 'solid-js';
import { parseDesignComponent } from '../core/design-component';

type Named = { html: string; name: string | undefined };

const sameSources = (
  a: Readonly<Record<string, string>>,
  b: Readonly<Record<string, string>>
) => {
  const names = Object.keys(a);
  return (
    names.length === Object.keys(b).length &&
    names.every((name) => a[name] === b[name])
  );
};

/**
 * Looks up the artifact on this canvas that design components import by a name.
 * The result changes only when a named source does, so moving or restyling
 * items never recomposes the artifacts that import them.
 */
export function createArtifactComponents(editor: GraphicsEditor) {
  const [document_, setDocument] = createSignal(editor.document);
  onCleanup(editor.subscribeDocument(setDocument));

  // Reading a name parses the source, so each source is read once.
  let names = new Map<string, Named>();
  const sources = createMemo(
    () => {
      const next = new Map<string, Named>();
      // No prototype, so a component named `toString` is found as itself.
      const byName: Record<string, string> = Object.create(null);
      for (const item of Object.values(document_().items)) {
        if (item.type !== 'artifact') continue;

        const { html } = item.geometry;
        const known = names.get(item.id);
        const named =
          known?.html === html
            ? known
            : { html, name: parseDesignComponent(html)?.name };
        next.set(item.id, named);
        if (named.name !== undefined) byName[named.name] ??= html;
      }

      names = next;
      return byName;
    },
    undefined,
    { equals: sameSources }
  );

  return (name: string) =>
    Object.hasOwn(sources(), name) ? sources()[name] : undefined;
}
