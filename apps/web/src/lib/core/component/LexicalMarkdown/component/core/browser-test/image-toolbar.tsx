import '@app/index.css';
import { MarkdownDocumentProvider } from '@block-md/context/markdown-document-context';
import { createMarkdownDocumentState } from '@block-md/context/markdown-document-state';
import { $getRoot } from 'lexical';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { buildConfig } from '../../../builder/MarkdownConfigBuilder';
import { MarkdownShell } from '../../../builder/MarkdownShell';
import { initializeLexical } from '../../../init';
import { INSERT_MEDIA_COMMAND } from '../../../plugins/media';
import { StaticMarkdownContext } from '../StaticMarkdown';

/** A 640x360 picture with a distinct quadrant, so crops are visible. */
function imageUrl() {
  const canvas = document.createElement('canvas');
  canvas.width = 640;
  canvas.height = 360;
  const context = canvas.getContext('2d');
  if (context) {
    context.fillStyle = '#4f7cff';
    context.fillRect(0, 0, 640, 360);
    context.fillStyle = '#ffb84f';
    context.fillRect(320, 0, 320, 180);
  }
  return canvas.toDataURL('image/png');
}

initializeLexical();

function Fixture() {
  const [saved, setSaved] = createSignal('');
  const editor = buildConfig('markdown')
    .namespace('image-toolbar')
    .withHistory()
    .withIds()
    .withMedia({ fileDrop: true });
  const [content, setContent] = createSignal<HTMLElement>();
  // The document view's context, outside any legacy block, as an opened
  // document has it.
  return (
    <MarkdownDocumentProvider
      context={{
        documentId: () => 'image-toolbar-doc',
        kind: () => 'document',
        documentSource: () => ({ type: 'loading' }),
        permissions: {
          canComment: () => true,
          canEdit: () => true,
          isOwner: () => true,
        },
        persistedName: () => 'Image toolbar',
        fallbackName: () => undefined,
        state: createMarkdownDocumentState(),
        element: content,
      }}
    >
      <StaticMarkdownContext>
        <main
          ref={setContent}
          class="h-dvh overflow-y-auto p-6 bg-page text-ink max-w-3xl space-y-6"
        >
          <h1 class="text-xl font-medium">Image toolbar</h1>
          <MarkdownShell
            config={editor}
            initialValue={'An opening paragraph.\n\nText above the image.'}
            ariaLabel="Document"
          />
          <button
            onClick={() => {
              editor.lexical.update(() => $getRoot().selectEnd());
              editor.lexical.dispatchCommand(INSERT_MEDIA_COMMAND, {
                type: 'url',
                url: imageUrl(),
                alt: 'Chart',
                mediaType: 'image',
              });
            }}
          >
            Insert image
          </button>
          <button onClick={() => setSaved(editor.controls.getMarkdown())}>
            Save
          </button>
          <button onClick={() => editor.lexical.setEditable(false)}>
            Make read-only
          </button>
          <button onClick={() => editor.lexical.setEditable(true)}>
            Make editable
          </button>
          <pre data-testid="saved-markdown" class="whitespace-pre-wrap">
            {saved()}
          </pre>
        </main>
      </StaticMarkdownContext>
    </MarkdownDocumentProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
