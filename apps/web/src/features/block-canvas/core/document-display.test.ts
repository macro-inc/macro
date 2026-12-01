import {
  createGraphicsEditor,
  createScene,
  type ShapeItem,
  translation,
} from '@macro-inc/graphics';
import { expect, it } from 'vitest';
import { setArtifactEmbedCommand } from './document-display';

const reference = (fileType: string): ShapeItem<'document'> => ({
  id: fileType,
  type: 'document',
  placement: {
    parentId: 'scene-root',
    sortKey: fileType === 'md' ? 'a0' : 'a1',
  },
  transform: translation(0, 0),
  appearance: { fill: 'transparent', stroke: 'transparent' },
  geometry: {
    width: 640,
    height: 480,
    documentId: `${fileType}-id`,
    fileType,
    name: 'Reference',
    display: 'embed',
  },
});

it('sets and clears an artifact’s scene and props, with undo', () => {
  const editor = createGraphicsEditor(
    createScene([reference('artifact'), reference('md')])
  );
  editor.execute(setArtifactEmbedCommand, {
    id: 'artifact',
    scene: 'pipeline',
    props: { account: 'proj-1', limit: 5 },
  });
  expect(editor.document.items.artifact).toMatchObject({
    geometry: {
      subpath: 'pipeline',
      props: { account: 'proj-1', limit: 5 },
      display: 'embed',
    },
  });

  editor.execute(setArtifactEmbedCommand, {
    id: 'artifact',
    scene: undefined,
    props: {},
  });
  const cleared = editor.document.items.artifact;
  expect(cleared?.type === 'document' && cleared.geometry).not.toHaveProperty(
    'subpath'
  );
  expect(cleared?.type === 'document' && cleared.geometry).not.toHaveProperty(
    'props'
  );

  editor.undo();
  expect(editor.document.items.artifact).toMatchObject({
    geometry: { subpath: 'pipeline' },
  });
  editor.dispose();
});

it('leaves other references alone', () => {
  const editor = createGraphicsEditor(createScene([reference('md')]));
  const before = editor.document;
  editor.execute(setArtifactEmbedCommand, {
    id: 'md',
    scene: 'pipeline',
    props: { a: 1 },
  });
  expect(editor.document).toBe(before);
  editor.dispose();
});
