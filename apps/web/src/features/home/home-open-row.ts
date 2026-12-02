import type { OpenEntity } from '../next-soup/actions/entity-action-context';

type HomeOpenRowOptions = {
  /** Whether Home shows a preview beside its list. */
  hasPreview: () => boolean;
  focusedEntityId: () => string | undefined;
  /** Focuses the row showing an entity, without scrolling the list. */
  focusEntityRow: (entityId: string) => void;
};

/**
 * The entity Home's preview shows. Home records each entity it previews, and
 * a keyboard move's row as soon as its delayed preview is due; until it has
 * recorded one (a preview restored with the page), the focused row is the
 * open one, so an action that focuses the row it acts on (a menu, a swipe)
 * pins the open one first.
 */
export function createHomeOpenRow(options: HomeOpenRowOptions) {
  let shown: { id: string | undefined } | undefined;
  const id = () => (shown ? shown.id : options.focusedEntityId());

  return {
    /** Home previewed `entityId`, is about to, or closed its preview. */
    previewed: (entityId: string | undefined) => {
      shown = { id: entityId };
    },
    /** Call before an action moves focus onto the row it acts on. */
    pin: () => {
      if (options.hasPreview()) shown ??= { id: options.focusedEntityId() };
    },
    /** What actions keep open, while Home shows a preview. */
    openEntity: (): OpenEntity | undefined => {
      if (!options.hasPreview()) return;
      const openId = id();
      return {
        id: openId,
        refocus: () => {
          if (openId !== undefined) options.focusEntityRow(openId);
        },
      };
    },
  };
}
