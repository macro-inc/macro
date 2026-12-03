import { ArtifactSurface } from '@app/features/block-artifact/components/artifact-surface';
import {
  CHAT_MAX_HEIGHT,
  fitEmbedHeight,
} from '@app/features/block-artifact/core/embed-height';
import type { ArtifactViewFetcher } from '@app/features/block-artifact/primitives/create-artifact-frame';
import { fetchArtifactView } from '@app/features/block-artifact/queries/artifact';
import { useAddArtifactToHome } from '@app/features/block-artifact/views/shared/add-to-home';
import { useHomeWidgets } from '@app/features/home-widgets/queries/home-widgets';
import { useHomeWidgetsAvailable } from '@app/features/home-widgets/views/shared/home-widgets-available';
import { t } from '@app/lib/i18n';
import { beginInteraction, TraceFlow, useFlow } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { EntityIcon } from '@core/component/EntityIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createNearViewport } from '@core/util/nearViewport';
import ArrowsOutSimple from '@icon/system/regular/arrows-out-simple.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import House from '@icon/system/regular/house.svg';
import { Button, cn } from '@ui';
import { createSignal, Show } from 'solid-js';
import { useArtifactCardMemory } from '../primitives/artifact-card-memory';
import { Card } from './kit/card';
import { useReferenceItem } from './reference-card';

/**
 * One live mount of the page as a flow, from the frame mounting (the card
 * scrolled near, or was shown again) until the page is ready: a phase of the
 * conversation's own load when it mounts during it, else a trace of its own.
 * `mount` counts the card's mounts, so a page scrolled back to reads as a
 * remount.
 */
function LivePage(props: {
  documentId: string;
  mount: number;
  interactive: boolean;
  onContentHeight: (height: number) => void;
}) {
  return (
    <TraceFlow
      name="artifact.chat"
      attributes={{
        'artifact.id': props.documentId,
        'artifact.chat.mount': props.mount,
      }}
    >
      <FlowPage {...props} />
    </TraceFlow>
  );
}

function FlowPage(props: {
  documentId: string;
  interactive: boolean;
  onContentHeight: (height: number) => void;
}) {
  const flow = useFlow();
  // The view request joins the mount's trace while it loads; a renewal
  // after the page is ready runs on its own.
  const fetchView: ArtifactViewFetcher = (documentId, version, scene) =>
    flow.run(() => fetchArtifactView(documentId, version, scene));
  return (
    <ArtifactSurface
      documentId={props.documentId}
      host="embed"
      interactive={props.interactive}
      fetchView={fetchView}
      onContentHeight={props.onContentHeight}
    />
  );
}

/**
 * An artifact an agent presented, shown in the conversation as its page: a
 * header with its name, when its data last refreshed, and controls to open
 * it beside the conversation and to hide the page; under it the page itself,
 * live, as tall as its content up to `CHAT_MAX_HEIGHT`.
 *
 * Only a card in or near view runs its page: one scrolled far away unmounts
 * its frame and keeps its height, so a long conversation holds a few live
 * pages at most. Inside an `ArtifactCardMemoryProvider` the height and a
 * hidden page also survive the transcript unmounting the card's row. On touch the page takes no input, so the conversation
 * scrolls over it, and a tap opens the artifact.
 */
export function ArtifactCard(props: { id: string }) {
  const item = useReferenceItem(
    () => ({ type: 'document', id: props.id, fileType: 'artifact' }),
    { refreshSummary: true }
  );
  const { openWithSplit } = useSplitLayout();
  const touch = isTouchDevice();
  const memory = useArtifactCardMemory();
  const remembered = memory?.get(props.id);
  const [shown, setShownSignal] = createSignal(remembered?.hidden !== true);
  const [contentHeight, setContentHeightSignal] = createSignal(
    remembered?.contentHeight
  );
  const [observe, near] = createNearViewport();
  let mounts = 0;
  // The person adds it to their Home themselves; the agent never does.
  const homeWidgetsAvailable = useHomeWidgetsAvailable();
  const homeWidgets = useHomeWidgets(homeWidgetsAvailable);
  const addToHome = useAddArtifactToHome();
  const canAddToHome = () =>
    homeWidgetsAvailable() &&
    homeWidgets.isSuccess &&
    !homeWidgets.data.some((widget) => widget.itemId === props.id);

  const remember = () =>
    memory?.set(props.id, {
      contentHeight: contentHeight(),
      hidden: !shown(),
    });
  const setShown = (value: boolean) => {
    setShownSignal(value);
    remember();
  };
  const setContentHeight = (height: number) => {
    setContentHeightSignal(height);
    remember();
  };

  const open = () => {
    const interaction = beginInteraction('artifact.chat.open', {
      attributes: { 'artifact.id': props.id },
    });
    try {
      // A new split on desktop; touch opens it in place, full screen.
      openWithSplit(
        { type: 'artifact', id: props.id },
        { preferNewSplit: true, activate: true }
      );
    } finally {
      interaction.end();
    }
  };

  const openOnKey = (event: KeyboardEvent) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    open();
  };

  return (
    <section
      class="flex w-full max-w-2xl min-w-0 flex-col gap-1"
      aria-label={item.title()}
      data-artifact-card
    >
      <header class="flex min-w-0 items-center gap-1.5 text-sm">
        <EntityIcon targetType={item.icon()} size="xs" />
        <span class="min-w-0 shrink-0 truncate font-medium text-ink">
          {item.title()}
        </span>
        <span class="min-w-0 flex-1 truncate text-ink-extra-muted">
          {item.meta()}
        </span>
        <Show when={canAddToHome()}>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            class="shrink-0 text-ink-muted"
            aria-label={t('homeWidgets.add')}
            tooltip={{ content: t('homeWidgets.add') }}
            disabled={addToHome.pending()}
            onClick={() => addToHome.add(props.id, { source: 'chat' })}
          >
            <House class="size-4" />
          </Button>
        </Show>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          class="shrink-0 text-ink-muted"
          aria-label={
            touch ? t('artifacts.chatOpen') : t('artifacts.chatExpand')
          }
          tooltip={{ content: t('artifacts.chatExpand') }}
          onClick={open}
        >
          <ArrowsOutSimple class="size-4" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          class="shrink-0 text-ink-muted"
          aria-expanded={shown()}
          aria-label={
            shown() ? t('artifacts.chatHide') : t('artifacts.chatShow')
          }
          tooltip={{
            content: shown()
              ? t('artifacts.chatHide')
              : t('artifacts.chatShow'),
          }}
          onClick={() => setShown(!shown())}
        >
          <CaretDown
            class={cn('size-4 transition-transform', !shown() && 'rotate-180')}
          />
        </Button>
      </header>
      <Show when={shown()}>
        <Card width="wide" data-agent-card="artifact">
          {/* A frame is interactive content, which a <button> may not hold. */}
          <div
            ref={observe}
            class="relative w-full"
            style={{
              height: `${fitEmbedHeight(contentHeight(), CHAT_MAX_HEIGHT)}px`,
            }}
            role={touch ? 'button' : undefined}
            tabIndex={touch ? 0 : undefined}
            aria-label={
              touch
                ? t('artifacts.embedOpen', { name: item.title() })
                : undefined
            }
            onClick={touch ? open : undefined}
            onKeyDown={touch ? openOnKey : undefined}
          >
            <Show when={near()}>
              {(_) => {
                // Runs once each time the page mounts.
                mounts += 1;
                return (
                  <LivePage
                    documentId={props.id}
                    mount={mounts}
                    interactive={!touch}
                    onContentHeight={setContentHeight}
                  />
                );
              }}
            </Show>
          </div>
        </Card>
      </Show>
    </section>
  );
}
