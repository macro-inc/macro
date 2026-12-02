/**
 * The artifact block: the standard document chrome (header, title menu,
 * Share, side panel with what the page uses) around the page, which runs in Macro's frame on the
 * artifact's own origin. Nested in a document card, it is only the page,
 * with the scene and props the card's embed settings set.
 */

import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { FileSidePanelSections, SidePanel } from '@components/app/side-panel';
import {
  useBlockId,
  useBlockNestedContext,
  useIsNestedBlock,
} from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { enableArtifacts } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMemo, Match, Show, Suspense, Switch } from 'solid-js';
import {
  decodeEmbedSettings,
  decodePropDeclarations,
  propsForPage,
  sceneForPage,
} from './core/embed-settings';
import { createArtifactPresentation } from './primitives/create-artifact-presentation';
import { createArtifactSelection } from './primitives/create-artifact-selection';
import { useArtifact } from './queries/artifact';
import { ArtifactEmbed } from './views/artifact-embed';
import { ArtifactHeader } from './views/artifact-header';
import { ArtifactAccessPanel } from './views/artifact-access-panel';
import { ArtifactView } from './views/artifact-view';
import { MobileArtifactEmbed } from './views/mobile/artifact-embed';
import { MobileArtifactHeader } from './views/mobile/artifact-header';

function Notice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

export type ArtifactBlockProps = {
  /**
   * The document card's `blockParams` when the block is embedded in a
   * document: its embed settings (`core/embed-settings.ts`).
   */
  blockParams?: Record<string, string>;
};

/**
 * The page embedded in a document: the version's current scene and props as
 * the embed sets them, keeping only those the version still declares. It
 * reports the page's content height to the card, which fits it.
 */
function EmbeddedArtifact(props: ArtifactBlockProps) {
  const blockId = useBlockId();
  const nested = useBlockNestedContext();
  const flag = useFeatureFlag(enableArtifacts);
  const artifact = useArtifact(() => blockId);

  // A refetch that changes nothing the page gets leaves the frame alone.
  const page = createMemo(
    () => {
      if (!artifact.isSuccess) return undefined;
      const settings = decodeEmbedSettings(props.blockParams);
      const { declares, scenes } = artifact.data.current;
      return {
        name: artifact.data.name,
        scene: sceneForPage(scenes, settings.scene),
        props: propsForPage(
          decodePropDeclarations(declares.props),
          settings.props
        ),
      };
    },
    undefined,
    { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) }
  );

  const onContentHeight = (height: number) =>
    nested?.parentContext?.onContentHeight?.(height);

  return (
    <Switch fallback={<Notice text={t('artifacts.loading')} />}>
      <Match when={!flag().loading && !flag().enabled}>
        <Notice text={t('artifacts.unavailable')} />
      </Match>
      <Match when={artifact.isError}>
        <Notice text={t('artifacts.loadFailed')} />
      </Match>
      <Match when={!flag().loading && page()}>
        {(page) => (
          <Show
            when={isTouchDevice()}
            fallback={
              <ArtifactEmbed
                documentId={blockId}
                name={page().name}
                scene={page().scene}
                props={page().props}
                onContentHeight={onContentHeight}
              />
            }
          >
            <MobileArtifactEmbed
              documentId={blockId}
              name={page().name}
              scene={page().scene}
              props={page().props}
              onContentHeight={onContentHeight}
            />
          </Show>
        )}
      </Match>
    </Switch>
  );
}

export default function ArtifactBlock(props: ArtifactBlockProps) {
  if (useIsNestedBlock()) {
    return <EmbeddedArtifact blockParams={props.blockParams} />;
  }

  useBlockEntityCommands();
  const blockId = useBlockId();
  const flag = useFeatureFlag(enableArtifacts);
  const selection = createArtifactSelection();
  const presentation = createArtifactPresentation(() => blockId);

  return (
    <DocumentBlockContainer>
      <div class="relative flex size-full flex-col overflow-hidden">
        <SidePanel.Layout defaultOpen={false} floating>
          <FileSidePanelSections />
          <div class="flex size-full min-w-0 flex-col overflow-hidden">
            <Suspense fallback={<Notice text={t('artifacts.loading')} />}>
              <Switch>
                <Match when={flag().loading}>
                  <Notice text={t('artifacts.loading')} />
                </Match>
                <Match when={!flag().enabled}>
                  <Notice text={t('artifacts.unavailable')} />
                </Match>
                <Match when={flag().enabled}>
                  <ArtifactAccessPanel documentId={blockId} />
                  <div class="relative">
                    <Show
                      when={isTouchDevice()}
                      fallback={
                        <ArtifactHeader
                          selection={selection}
                          presentation={presentation}
                        />
                      }
                    >
                      <MobileArtifactHeader selection={selection} />
                    </Show>
                  </div>
                  <div class="relative min-h-0 w-full grow overflow-hidden">
                    <ArtifactView
                      selection={selection}
                      presentation={presentation}
                    />
                  </div>
                </Match>
              </Switch>
            </Suspense>
          </div>
        </SidePanel.Layout>
      </div>
    </DocumentBlockContainer>
  );
}
