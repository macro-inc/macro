import FileIcon from '@icon/system/regular/file.svg';
import FileCodeIcon from '@icon/system/regular/file-code.svg';
import FileTextIcon from '@icon/system/regular/file-text.svg';
import { FileTree } from '@ui/components/FileTree';
import { createMemo } from 'solid-js';
import { FILE_TREE_SPEC } from '../core/specs/file-tree';
import { defineElement } from '../primitives/define-element';

/** The page's `items`: an array, of which only non-empty strings count,
 * once each. */
function readPaths(items: unknown): string[] {
  if (!Array.isArray(items)) return [];
  return [
    ...new Set(
      items.filter(
        (item): item is string => typeof item === 'string' && item !== ''
      )
    ),
  ];
}

const CODE_FILE =
  /\.(?:[cm]?[jt]sx?|rs|py|go|rb|java|kt|swift|c|h|cpp|cs|css|html|json|ya?ml|toml|sh)$/i;
const TEXT_FILE = /\.(?:md|mdx|txt|rst)$/i;

function FileGlyph(props: { path: string }) {
  if (CODE_FILE.test(props.path)) return <FileCodeIcon />;
  if (TEXT_FILE.test(props.path)) return <FileTextIcon />;
  return <FileIcon />;
}

export function defineFileTree() {
  defineElement(FILE_TREE_SPEC, ({ props, set, emit }) => {
    const paths = createMemo(() => readPaths(props.items));
    return (
      <FileTree.Root
        aria-label={props.label ?? 'Files'}
        class="min-w-48"
        items={paths()}
        path={(path) => path}
        selected={props.selected}
        onSelect={(path) => {
          set('selected', path);
          emit('change');
        }}
      >
        {(file) => (
          <>
            <FileTree.Icon>
              <FileGlyph path={file.path} />
            </FileTree.Icon>
            <FileTree.Name />
          </>
        )}
      </FileTree.Root>
    );
  });
}
