import { useViewTabHotkeys } from '@app/components/view-shell';
import { useConversationName } from '@app/features/teammate-sidebar/primitives/conversation-name';
import { TeammateHeaderFace } from '@app/features/teammate-sidebar/views/teammate-header-face';
import { withChannelTabIcons } from '@channel/Channel/channel-tab-icons';
import type { ChannelTabId } from '@channel/Channel/channel-tabs';
import { ChannelTopIcon } from '@channel/components/ChannelTopIcon';
import { CollapsibleHeaderItem } from '@components/app/split-layout/components/CollapsibleItem';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import { SplitHeaderLeft } from '@components/app/split-layout/components/SplitHeader';
import {
  SplitLabel,
  titleFileMenuMount,
} from '@components/app/split-layout/components/SplitLabel';
import {
  splitRootScope,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { useBlockId } from '@core/block';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { ChannelParticipant } from '@queries/channel/types';
import type { ChannelType } from '@service-storage/generated/schemas/channelType';
import { type TabOption, Tabs } from '@ui';
import { createSignal, Show } from 'solid-js';

type TopProps = {
  channelType: ChannelType;
  participants: ChannelParticipant[];
  channelName: string;
  channelId: string;
};

type ChannelTopLeftProps = TopProps & {
  lockRename?: boolean;
  tabs?: readonly TabOption<ChannelTabId>[];
  activeTab?: ChannelTabId;
  onTabChange?: (value: ChannelTabId) => void;
};

export function ChannelTopLeft(props: ChannelTopLeftProps) {
  const panel = useSplitPanelOrThrow();
  const blockId = useBlockId();
  const channelName = useConversationName(
    blockId,
    props.channelName ?? 'New Channel'
  );

  const hasTabsMenu = () => !!(props.tabs?.length && props.onTabChange);
  const [tabsElement, setTabsElement] = createSignal<HTMLElement>();
  useViewTabHotkeys<ChannelTabId>({
    scopeId: splitRootScope(panel),
    enabled: () => panel.isPanelActive() && hasTabsMenu(),
    tabs: tabsElement,
    ids: () => (props.tabs ?? []).map((tab) => tab.value),
    activeId: () => props.activeTab,
    setActiveId: (id) => props.onTabChange?.(id),
    label: (id) => props.tabs?.find((tab) => tab.value === id)?.label ?? id,
  });

  return (
    <SplitHeaderLeft>
      <HeaderIsland class="shrink">
        <div class="ph-no-capture z-split-header-content relative flex items-center gap-2 max-w-full h-full shrink min-w-15">
          <TeammateHeaderFace>
            <ChannelTopIcon
              channelId={props.channelId}
              channelType={props.channelType}
              participants={props.participants}
            />
          </TeammateHeaderFace>
          <SplitLabel
            label={channelName() ?? 'New Channel'}
            lockRename={props.lockRename}
            renameOverrides={{ channelType: props.channelType }}
            maxDisplayLength={48}
          />
          <div
            class="shrink-0 flex items-center h-full"
            ref={titleFileMenuMount(panel)}
          />
        </div>
      </HeaderIsland>
      <Show when={!isTouchDevice() && hasTabsMenu() && props.activeTab}>
        <CollapsibleHeaderItem
          id="channel-tabs"
          priority={1}
          containerClass="ph-no-capture min-w-0 shrink-0 h-full mx-2"
        >
          {(isCollapsed) => (
            <Tabs
              ref={setTabsElement}
              aria-label="Channel sections"
              size="sm"
              options={
                isCollapsed()
                  ? withChannelTabIcons(props.tabs ?? [])
                  : (props.tabs ?? [])
              }
              iconOnly={isCollapsed()}
              value={props.activeTab}
              onChange={(value) => props.onTabChange?.(value)}
            />
          )}
        </CollapsibleHeaderItem>
      </Show>
    </SplitHeaderLeft>
  );
}
