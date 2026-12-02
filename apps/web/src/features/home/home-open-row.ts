import type { ListFocusOptions, ListKey } from '@app/components/list';
import type { OpenEntity } from '../next-soup/actions/entity-action-context';

/** An entity Home can preview, with the key of the preview it opens. */
export type PreviewedEntity = { id: string; previewKey: string };

type HomeOpenRowOptions = {
  /**
   * The key of what the preview beside the list shows, like
   * `PreviewedEntity.previewKey`; undefined while none shows beside it.
   */
  shownPreviewKey: () => string | undefined;
  focusedEntity: () => PreviewedEntity | undefined;
  /** The entity the list's rows open as `previewKey`, if exactly one does. */
  entityShowing: (previewKey: string) => PreviewedEntity | undefined;
  /** The list row showing an entity, while the list shows one. */
  rowIdOf: (entityId: string) => string | undefined;
  list: {
    focus: { set: (key: ListKey, options?: ListFocusOptions) => unknown };
    selection: { setAnchor: (key: ListKey) => void };
  };
  /** Gives the list the keyboard without scrolling it. */
  focusList: () => void;
};

/**
 * The entity Home's preview shows: the last one Home previewed while the
 * preview still shows it, else the focused row's (a preview restored with the
 * page), else the one row that opens what the preview shows (one the host
 * kept when it refused another, or split Back). An action that focuses the
 * row it acts on (a menu, a swipe) pins it first. While a keyboard move's
 * preview is due, or when no row tells, actions move on from focus, as
 * without a preview.
 */
export function createHomeOpenRow(options: HomeOpenRowOptions) {
  let recorded: PreviewedEntity | undefined;
  let previewDue = false;
  const current = () => {
    if (previewDue) return;
    const key = options.shownPreviewKey();
    if (key === undefined) return;
    const shows = (entity: PreviewedEntity | undefined) =>
      entity?.previewKey === key ? entity : undefined;
    return (
      shows(recorded) ??
      shows(options.focusedEntity()) ??
      options.entityShowing(key)
    );
  };

  return {
    /** Home asked to preview `entity`, or closed its preview. */
    previewed: (entity: PreviewedEntity | undefined) => {
      recorded = entity;
      previewDue = false;
    },
    /** A keyboard move's delayed preview is due, or no longer is. */
    setPreviewDue: (due: boolean) => {
      previewDue = due;
    },
    /** Call before an action moves focus onto the row it acts on. */
    pin: () => {
      recorded = current() ?? recorded;
    },
    /** What actions keep open, while Home shows it beside the list. */
    openEntity: (): OpenEntity | undefined => {
      const open = current();
      if (!open) return;
      return {
        id: open.id,
        refocus: () => {
          const rowId = options.rowIdOf(open.id);
          if (rowId === undefined) return;
          options.list.focus.set(rowId, {
            reason: 'programmatic',
            force: true,
          });
          options.list.selection.setAnchor(rowId);
          options.focusList();
        },
      };
    },
  };
}
