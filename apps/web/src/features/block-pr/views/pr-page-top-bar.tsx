import { ViewBreadcrumbs, ViewShell } from '@app/components/view-shell';
import { AskMacroButton } from '@app/features/chat/ChatWithAgentButton';
import { t } from '@app/lib/i18n';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import { SidePanel } from '@components/app/side-panel';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import { ScrollArea } from '@core/component/ScrollArea';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import * as Popover from '@kobalte/core/popover';
import { children, type JSX, Match, onCleanup, Show, Switch } from 'solid-js';
import { Transition } from 'solid-transition-group';
import { PrStatusIcon } from '../component/PrStatus';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { prLifecycleStatus } from '../primitives/pr-page-state';
import { prHtmlUrl } from '../util/prKey';
import { PrDetailsColumn } from './shared/pr-details';
import type { PrPageViewProps } from './shared/pr-page-view-props';

/** Real DOM groups own flex placement; TopBarTitle is a fragment on desktop. */
export function PrPageTopBar(
  props: PrPageViewProps & {
    page?: PrPageReadModel;
    changesVisible: boolean;
    floatingDetails: boolean;
    detailsOpen: boolean;
    onDetailsOpenChange: (open: boolean) => void;
    checksOpen: boolean;
    onChecksOpenChange: (open: boolean) => void;
    onFile: (path: string) => void;
  }
) {
  const name = () => props.page?.pullRequest.name ?? t('prPage.loading');
  const inlineHeader = useSplitHeaderScope();
  const detailsTooltip = { tooltip: t('prPage.details') };
  return (
    <>
      <SidePanel.HeaderActions>
        <HeaderActionGroup label={t('prPage.stateActions')}>
          <Show when={props.page}>
            {(current) => (
              <AskMacroButton
                grouped
                entity={{
                  type: 'pr',
                  id: current().id,
                  url: current().pullRequest.url ?? prHtmlUrl(current().prRef),
                }}
              />
            )}
          </Show>
        </HeaderActionGroup>
      </SidePanel.HeaderActions>
      <PrTopBarFrame
        title={
          <div
            class="flex min-w-0 items-center gap-2"
            style={{ flex: inlineHeader ? '0 1 auto' : '1 1 0%' }}
          >
            <ViewShell.TopBarTitle>
              <Switch>
                <Match when={props.hosted}>
                  <ViewBreadcrumbs.Outlet aria-label={t('prPage.location')} />
                </Match>
                <Match when={true}>
                  <span class="flex min-w-0 items-center gap-2">
                    <PrStatusIcon
                      status={prLifecycleStatus(props.page?.pullRequest)}
                      class="shrink-0"
                    />
                    <span class="ph-no-capture truncate text-sm font-medium">
                      {name()}
                    </span>
                  </span>
                </Match>
              </Switch>
              {props.fileMenu}
            </ViewShell.TopBarTitle>
          </div>
        }
        actions={
          <div class="ml-auto flex shrink-0 items-center gap-2 touch:gap-1">
            <SidePanel.HeaderActionsOutlet />
            <Show when={props.page}>
              {(current) => (
                <ShareTrigger
                  id={current().id}
                  blockType="pr"
                  size="sm"
                  disabled={props.shareEnabled === false}
                  onClick={props.share}
                />
              )}
            </Show>
            <Show
              when={props.floatingDetails}
              fallback={
                <SidePanel.Toggle open={undefined} {...detailsTooltip} />
              }
            >
              <FloatingDetailsToggle {...props} />
            </Show>
          </div>
        }
      />
    </>
  );
}

function FloatingDetailsToggle(props: Parameters<typeof PrPageTopBar>[0]) {
  onCleanup(() => props.onDetailsOpenChange(false));
  return (
    <Popover.Root
      forceMount
      open={props.detailsOpen}
      onOpenChange={(open) => props.onDetailsOpenChange(open)}
      placement="bottom-end"
      gutter={8}
    >
      <Popover.Trigger
        as={SidePanel.Toggle}
        open={props.detailsOpen}
        tooltip={t('prPage.details')}
      />
      <Popover.Portal>
        <Transition
          enterActiveClass="transition-[opacity,translate] duration-120 ease-out motion-reduce:duration-0"
          enterClass="opacity-0 translate-x-1"
          enterToClass="opacity-100 translate-x-0"
          exitActiveClass="transition-[opacity,translate] duration-70 ease-out motion-reduce:duration-0"
          exitClass="opacity-100 translate-x-0"
          exitToClass="opacity-0 translate-x-1"
        >
          <Show when={props.detailsOpen}>
            <Popover.Content
              class="menu-surface z-modal flex w-80 max-w-[calc(100vw-(--spacing(6)))] max-h-[70dvh] flex-col overflow-hidden rounded-xl"
              aria-label={t('prPage.details')}
              inert={!props.detailsOpen}
            >
              <ScrollArea.Root>
                <ScrollArea.Viewport>
                  <Show when={props.page}>
                    {(current) => (
                      <PrDetailsColumn
                        page={current()}
                        onFile={props.onFile}
                        onTask={props.onTask}
                        checksOpen={props.checksOpen}
                        agentSessions={props.agentSessions}
                        references={props.references}
                        onNavigate={() => props.onDetailsOpenChange(false)}
                        onChecksOpenChange={(open) =>
                          props.onChecksOpenChange(open)
                        }
                      />
                    )}
                  </Show>
                </ScrollArea.Viewport>
                <ScrollArea.Scrollbar />
              </ScrollArea.Root>
            </Popover.Content>
          </Show>
        </Transition>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** Inline previews own the row; contribute to their scoped header instead of adding another row. */
function PrTopBarFrame(props: { title: JSX.Element; actions: JSX.Element }) {
  const title = children(() => props.title);
  const actions = children(() => props.actions);
  return (
    <Show
      when={useSplitHeaderScope()}
      fallback={
        <ViewShell.TopBar>
          {title()}
          {actions()}
        </ViewShell.TopBar>
      }
    >
      <SplitHeaderLeft>{title()}</SplitHeaderLeft>
      <SplitHeaderRight>{actions()}</SplitHeaderRight>
    </Show>
  );
}
