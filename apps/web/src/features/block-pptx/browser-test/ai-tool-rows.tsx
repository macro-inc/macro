// The handler map first: entering the chat tool modules through one of its
// renderers would evaluate that renderer before the module cycle resolves.
import '@core/component/AI/component/tool/handler';
import {
  editPresentationHandler,
  renderPresentationHandler,
} from '@core/component/AI/component/tool/Presentation';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import type { Component } from 'solid-js';
import { Dynamic, render } from 'solid-js/web';
import '../../../index.css';

/**
 * The chat rows of RenderPresentation and EditPresentation results, as stored
 * results arrive: slide images are referenced by file id and loaded from the
 * deck's render route, which the browser test answers.
 */
const DOCUMENT = '019fd3b9-3c6c-7c05-89c2-a27f01218140';
const renderContext = {
  isStreaming: false,
  grouped: false,
  followedBy: () => false,
};

// Renders are read as a signed-in account; the fixture stands one in.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|viewer@example.com',
  authenticated: true,
});

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <main class="mx-auto flex max-w-2xl flex-col gap-6 bg-page p-4 text-ink">
        <div data-tool-row="render">
          <Dynamic
            component={
              renderPresentationHandler.render as Component<
                Record<string, unknown>
              >
            }
            tool={{
              name: 'RenderPresentation',
              data: { documentId: DOCUMENT, slides: [2, 3, 4, 5, 6] },
            }}
            response={{
              name: 'RenderPresentation',
              data: {
                documentId: DOCUMENT,
                slideCount: 9,
                images: [
                  { fileId: 'render-2', slides: [2], width: 1568, height: 882 },
                  {
                    fileId: 'render-3456',
                    slides: [3, 4, 5, 6],
                    width: 1568,
                    height: 898,
                  },
                ],
                omitted: [],
                imagesShownOnce: 2,
              },
            }}
            renderContext={renderContext}
          />
        </div>
        <div data-tool-row="edit">
          <Dynamic
            component={
              editPresentationHandler.render as Component<
                Record<string, unknown>
              >
            }
            tool={{
              name: 'EditPresentation',
              data: { documentId: DOCUMENT, operations: [{ op: 'setText' }] },
            }}
            response={{
              name: 'EditPresentation',
              data: {
                documentId: DOCUMENT,
                created: [],
                structureChanged: false,
                changedSlides: 'Slide 2 (id 257) ...',
                preview: {
                  slideCount: 9,
                  images: [
                    {
                      fileId: 'render-2',
                      slides: [2],
                      width: 1568,
                      height: 882,
                    },
                  ],
                  omitted: [],
                },
                imagesShownOnce: 1,
              },
            }}
            renderContext={renderContext}
          />
        </div>
        <div data-tool-row="edit-no-preview">
          <Dynamic
            component={
              editPresentationHandler.render as Component<
                Record<string, unknown>
              >
            }
            tool={{
              name: 'EditPresentation',
              data: { documentId: DOCUMENT, operations: [{ op: 'setText' }] },
            }}
            response={{
              name: 'EditPresentation',
              data: {
                documentId: DOCUMENT,
                created: [],
                structureChanged: false,
                changedSlides: 'Slide 4 (id 259) ...',
                imagesShownOnce: 0,
              },
            }}
            renderContext={renderContext}
          />
        </div>
        <div data-tool-row="render-unavailable">
          <Dynamic
            component={
              renderPresentationHandler.render as Component<
                Record<string, unknown>
              >
            }
            tool={{
              name: 'RenderPresentation',
              data: { documentId: DOCUMENT, slides: [7] },
            }}
            response={{
              name: 'RenderPresentation',
              data: {
                documentId: DOCUMENT,
                slideCount: 9,
                images: [
                  { fileId: 'render-7', slides: [7], width: 1568, height: 882 },
                ],
                omitted: [],
                imagesShownOnce: 1,
              },
            }}
            renderContext={renderContext}
          />
        </div>
      </main>
    </QueryClientProvider>
  ),
  root
);
