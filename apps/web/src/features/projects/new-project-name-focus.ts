/**
 * Marks the project composer's name field. The tap that opens a composer
 * passes `NEW_PROJECT_NAME_SELECTOR` to `triggerFocusNewElement` to raise the
 * keyboard; kept apart from the composer so callers don't load it.
 */
export const PROJECT_NAME_ATTRIBUTE = 'data-project-composer-name';
export const NEW_PROJECT_NAME_SELECTOR = `input[${PROJECT_NAME_ATTRIBUTE}]`;
