import { elementSpec } from '../element-spec';

export const FILE_TREE_SPEC = elementSpec({
  tag: 'macro-file-tree',
  component: 'FileTree',
  summary:
    'A tree of files built from their paths, like the sidebar’s folder trees: folders open and close, a file can be selected. For changed files, attachments, or a repository listing.',
  properties: {
    items: {
      kind: 'json',
      description:
        'The file paths, `/`-separated, as an array of strings, e.g. `["src/app.ts","src/lib/util.ts","README.md"]` (the attribute is JSON). Folders come from the paths; a folder with a single subfolder shows as one row (`src/lib`). Folders start open.',
    },
    selected: {
      kind: 'string',
      reflect: true,
      description:
        'Path of the selected file, highlighted. Changes as the person clicks a file.',
    },
    label: {
      kind: 'string',
      description: 'Accessible name of the tree, e.g. `Changed files`.',
    },
  },
  events: {
    change:
      'The person selected a file; `selected` holds its path. Clicking the selected file again sends it again.',
  },
  example:
    '<macro-file-tree label="Files" items=\'["src/app.ts","src/lib/util.ts","README.md"]\'></macro-file-tree>',
});
