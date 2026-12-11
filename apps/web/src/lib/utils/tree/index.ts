// Functions for any tree whose nodes name their parent by id: folders, nested
// tasks, threaded items. They read ids only, through a `parentOf` function
// the caller gives, so a caller keeps its own items and finds them by id.

export { ancestorIds } from './ancestors';
export { subtreeEndIndex } from './insert';
export { type TreeRowRails, treeRowRails } from './rails';
export { type TreeRow, treeRows } from './rows';
export { visibleTreeRows } from './visible';
