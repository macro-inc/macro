import {
  lexicalPinnedPropertyStore,
  type PinnedPropertyStore,
} from '@core/component/LexicalMarkdown/plugins/pinned-properties/store';
import {
  pinnedTogether,
  resolvePinnedPropertyIds,
} from '@property/core/pinned-property-ids';
import type { Property } from '@property/types';
import type { LexicalEditor } from 'lexical';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from 'solid-js';

/**
 * The pin store of whichever engine mounted the document body. The native
 * runtime brings its own store, so this shared module imports no native code.
 */
export function createDocumentPinnedPropertyStore(body: {
  readonly editor: Accessor<LexicalEditor | undefined>;
  readonly native: Accessor<PinnedPropertyStore | undefined>;
}): Accessor<PinnedPropertyStore | undefined> {
  return createMemo(() => {
    const editor = body.editor();
    return editor ? lexicalPinnedPropertyStore(editor) : body.native();
  });
}

/** Observe and update the pins persisted in the collaborative document. */
export function createPinnedProperties(
  store: Accessor<PinnedPropertyStore | undefined>,
  defaultDefinitionIds: Accessor<readonly string[]> = () => [],
  /** Start Date and Due Date pin and unpin together. */
  pairsDates: Accessor<boolean> = () => false
) {
  const [ids, setIds] = createSignal<string[] | undefined>();
  createEffect(() => {
    const current = store();
    if (!current) {
      setIds(undefined);
      return;
    }
    setIds(current.read());
    onCleanup(
      current.subscribe(() => {
        setIds(current.read());
      })
    );
  });
  const update = (
    id: string,
    properties: readonly Property[],
    pin: boolean,
    propertyDefinitionId?: string
  ) => {
    const current = store();
    if (!current) return;
    const defaults = defaultDefinitionIds();
    const definitionId =
      propertyDefinitionId ??
      properties.find((property) => property.propertyId === id)
        ?.propertyDefinitionId;
    const targets = pinnedTogether(
      properties,
      definitionId,
      pairsDates(),
      pin
    ) ?? [{ propertyId: id, definitionId }];
    current.update((storedIds) => {
      const selected = resolvePinnedPropertyIds(
        properties,
        storedIds,
        defaults
      );
      const operations: { id: string; pin: boolean }[] = [];
      // Materialize defaults and resolve placeholder IDs using the existing commands.
      for (const propertyId of selected) {
        if (!storedIds?.includes(propertyId)) {
          operations.push({ id: propertyId, pin: true });
        }
      }
      for (const propertyId of storedIds ?? []) {
        if (!selected.includes(propertyId)) {
          operations.push({ id: propertyId, pin: false });
        }
      }
      for (const target of targets) {
        operations.push({ id: target.propertyId, pin });
        if (!pin && target.definitionId) {
          operations.push({ id: `pending:${target.definitionId}`, pin: false });
        }
      }
      return operations;
    });
  };
  return {
    ids,
    /** Whether a document body is mounted to read and store pins. */
    ready: () => store() !== undefined,
    pin: (id: string, properties: readonly Property[] = []) =>
      update(id, properties, true),
    unpin: (
      id: string,
      properties: readonly Property[] = [],
      definitionId?: string
    ) => update(id, properties, false, definitionId),
  };
}
