/**
 * The entity Home's preview shows. Home records each entity it previews; until
 * it has previewed one (a preview restored with the page), the focused row is
 * the open one, so an action that focuses the row it acts on (a menu, a swipe)
 * pins the open one first.
 */
export function createHomeOpenRow(focusedEntityId: () => string | undefined) {
  let shown: { id: string | undefined } | undefined;

  return {
    id: () => (shown ? shown.id : focusedEntityId()),
    /** Home previewed `id`, or closed its preview. */
    previewed: (id: string | undefined) => {
      shown = { id };
    },
    /** Call before an action moves focus onto the row it acts on. */
    pin: () => {
      shown ??= { id: focusedEntityId() };
    },
  };
}
