/**
 * The artifact block: the standard document chrome (header, title menu,
 * Share, side panel) around the page, which runs in Macro's frame on the
 * artifact's own origin.
 */

import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { FileSidePanelSections, SidePanel } from '@components/app/side-panel';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { enableArtifacts } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Match, Show, Suspense, Switch } from 'solid-js';
import { createArtifactSelection } from './primitives/create-artifact-selection';
import { ArtifactHeader } from './views/artifact-header';
import { ArtifactView } from './views/artifact-view';
import { MobileArtifactHeader } from './views/mobile/artifact-header';

function Notice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

export default function ArtifactBlock() {
  useBlockEntityCommands();
  const flag = useFeatureFlag(enableArtifacts);
  const selection = createArtifactSelection();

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
                  <div class="relative">
                    <Show
                      when={isTouchDevice()}
                      fallback={<ArtifactHeader selection={selection} />}
                    >
                      <MobileArtifactHeader selection={selection} />
                    </Show>
                  </div>
                  <div class="relative min-h-0 w-full grow overflow-hidden">
                    <ArtifactView selection={selection} />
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
