/**
 * How long typing pauses before a search asks the search service: Search's
 * service search, and Cmd+K's while its cache is late. Each pause sends one
 * request rather than one per keystroke.
 */
export const SERVICE_SEARCH_DEBOUNCE_MS = 300;
