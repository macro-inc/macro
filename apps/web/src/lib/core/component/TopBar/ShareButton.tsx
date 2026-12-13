import {
  AccessRequestError,
  DirectAccessView,
  PermissionRequestsView,
  RequestAccessView,
  useShareRequests,
} from '@app/features/access-requests/access-requests';
import type { SharingSource } from '@app/features/access-requests/context/contracts';
import { shareEntity } from '@app/features/access-requests/core/types';
import { useShareRequestTrigger } from '@app/features/access-requests/share-request-trigger';
import { DirectAccessInvite } from '@app/features/access-requests/views/DirectAccessInvite';
import {
  updatePipelineSharePermissions,
  updatePipelineTeamShare,
} from '@app/features/crm/sharing-adapter';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { useIsAuthenticated } from '@core/auth';
import {
  type BlockAlias,
  type BlockName,
  createBlockEffect,
  createBlockResource,
  isInBlock,
  useBlockAliasedName,
  useBlockId,
  useBlockName,
  useMaybeBlockAliasedName,
  useMaybeBlockId,
} from '@core/block';
import { EntityIcon } from '@core/component/EntityIcon';
import {
  type UnderlineTabItem,
  UnderlineTabs,
} from '@core/component/UnderlineTabs';
import { UserIcon } from '@core/component/UserIcon';
import { resolveBlockAlias } from '@core/constant/allBlocks';
import {
  ENABLE_MARKDOWN_COMMENTS,
  ENABLE_MARKDOWN_LIVE_COLLABORATION,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import clickOutside from '@core/directive/clickOutside';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { blockHotkeyScopeSignal } from '@core/signal/blockElement';
import { blockEditPermissionEnabledSignal } from '@core/signal/load';
import { useIsDocumentOwner } from '@core/signal/permissions';
import type { WithCustomUserInput } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ResultError } from '@core/util/result';
import { buildSimpleEntityUrl } from '@core/util/url';
import { useCopyLink } from '@core/util/useCopyLink';
import { OwnerLabel } from '@entity/owner/owner-display';
import IconShared from '@icon/share.svg';
import ChevronDownIcon from '@icon/system/regular/caret-down.svg';
import IconComment from '@icon/system/regular/chat-teardrop.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import IconEye from '@icon/system/regular/eye.svg';
import IconLink from '@icon/system/regular/link.svg';
import IconEdit from '@icon/system/regular/pencil.svg';
import UserCircle from '@icon/system/regular/user-circle.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import IconX from '@icon/system/regular/x.svg';
import type { Span } from '@macro-inc/observability';
import { updateAgentSessionSharePermissions } from '@queries/agent-session/share-permissions';
import {
  isCallTeamShareable,
  setCallRecordTeamShareCache,
  sharePermissionFromCallRecord,
  updateCallTeamShare,
  useCallRecordQuery,
} from '@queries/call/call';
import { updateExternalChatPermissions } from '@queries/external-chats/share-permissions';
import { updateInitiativeSharePermissions } from '@queries/initiative/share-permissions';
import {
  fetchSharePermissions,
  invalidateSharePermissions,
  prefetchShareChannelNames,
  prefetchSharePermissions,
  shareChannelNamesQueryOptions,
  sharedChannelIds,
  sharePermissionsQueryOptions,
} from '@queries/share/share-permissions';
import { updateDatabaseSharePermissions } from '@queries/storage/databases';
import {
  updateEntitySharePolicy,
  usesGraphqlSharePolicy,
} from '@queries/storage/entity-mutations';
import { updateFormSharePermissions } from '@queries/storage/forms';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { blockNameToItemType } from '@service-storage/client';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { LinkShare } from '@service-storage/generated/schemas/linkShare';
import type { SharePermissionV2 } from '@service-storage/generated/schemas/sharePermissionV2';
import { createCallback } from '@solid-primitives/rootless';
import { useNavigate } from '@solidjs/router';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import {
  Button,
  ButtonGroup,
  CopyButton,
  Dropdown,
  type ManagedDialogProps,
  Panel,
  Tabs,
  Tooltip,
} from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import type { Result } from 'neverthrow';
import {
  type Component,
  type ComponentProps,
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CustomScrollbar } from '../CustomScrollbar';
import { ForwardToChannel } from '../ForwardToChannel';
import { Permissions } from '../SharePermissions';
import { toast } from '../Toast/Toast';
import { ScrollIndicators } from '../VerticalScrollIndicators';
import { AccessInheritanceBanner } from './AccessInheritanceBanner';
import { openLoginModal } from './LoginButton';
import {
  buildLinkSharePayload,
  buildLinkShareScopePayload,
  buildTeamSharePayload,
  capPublicLinkLevel,
  getLinkShareScope,
  getLinkShareScopeCopy,
  getShareItemNoun,
  getShareStatus,
  getTeamShareScope,
  getTeamShareScopeCopy,
  isTeamShareSupportedForItem,
  LINK_SHARE_SCOPE_OPTIONS,
  type LinkSharePayload,
  type LinkShareScope,
  linkShareLevelsForScope,
  type ShareItemType,
  type TeamSharePayload,
  type TeamShareScope,
  teamShareScopeOptionsForItem,
} from './linkShare';
import { ShareDialogFrame, ShareDialogTitle } from './ShareDialogFrame';
import { getShareDrawerRecipientInput } from './ShareDrawer';
import { ShareStatusBadge } from './ShareStatusBadge';

false && clickOutside;

const isLinkSharingDisabledForItem = (itemType: ShareItemType): boolean =>
  itemType === 'email' ||
  itemType === 'project' ||
  itemType === 'database' ||
  // A form's public link is its audience, set on the form, not a share permission.
  itemType === 'form' ||
  itemType === 'crm_pipeline';

/** Blocks, plus native entities that are shared without one. */
type ShareBlockType = BlockName | BlockAlias | 'initiative' | 'external_chat';

function shareUrl(type: ShareBlockType, id: string): string {
  if (type === 'external_chat')
    return buildSimpleEntityUrl({ type: 'external/whatsapp', id });
  return buildSimpleEntityUrl({ type, id });
}

/**
 * The levels an item's link can grant. An artifact's page runs as whoever
 * opens it, so nobody arriving by its link may change anything.
 */
function linkShareLevelsFor(
  itemType: ShareItemType,
  blockAlias?: ShareBlockType
): readonly AccessLevel[] | undefined {
  if (blockAlias === 'artifact') return ['view'];
  return shareLevelsFor(itemType, blockAlias);
}

/**
 * The levels a recipient can hold on an item: forms have no comments, and a
 * external chat is read-only in Macro (sending follows provider membership).
 */
export function shareLevelsFor(
  itemType: ShareItemType,
  blockAlias?: ShareBlockType
): readonly AccessLevel[] | undefined {
  if (itemType === 'form') return ['view', 'edit'];
  // Edit on a shared email thread lets the recipient reply from their own inbox.
  if (itemType === 'email') return ['view', 'edit'];
  if (
    itemType === 'document' &&
    blockAlias &&
    blockAlias !== 'external_chat' &&
    resolveBlockAlias(blockAlias) === 'md'
  ) {
    const levels: AccessLevel[] = ['view'];
    if (ENABLE_MARKDOWN_COMMENTS) levels.push('comment');
    if (ENABLE_MARKDOWN_LIVE_COLLABORATION) levels.push('edit');
    return levels;
  }
  if (itemType === 'external_chat') return ['view'];
  return undefined;
}

// Only these items' owners (a pipeline's editors) can grant access, so only
// they may forward. Their links don't grant access to recipients either.
const RESTRICTED_SHARE_DESCRIPTIONS: Partial<Record<ShareItemType, string>> = {
  external_chat:
    'Only the owner can share access to this chat. Sending always requires your own connected account.',
  crm_pipeline:
    'Only editors can share this pipeline. You can copy a link for people who already have access.',
  agent_session:
    'Only the owner can share access to this session. You can copy a link for people who already have access.',
  initiative:
    'Only the owner can share access to this project. You can copy a link for people who already have access.',
};

/** Copies a share link; false means nothing reached the clipboard. */
type CopyLinkHandler = () => void | boolean | Promise<void | boolean>;

/**
 * What copying an entity's own link does for its recipients, shown in the
 * header copy button's tooltip on desktop (the button confirms in place).
 */
const SHARE_LINK_SUBTEXT =
  'Sending this link in a Macro message will automatically update permissions to include recipients.';

type ChannelPermissionSetter = (
  channelId: string,
  accessLevel: AccessLevel
) => Promise<boolean | undefined>;

/**
 * Where a forwarded message points. Nothing grants a native project or a
 * pipeline on send, so recipients could not open it yet: both grant first.
 */
function forwardTarget(
  blockAlias: ShareBlockType,
  id: string,
  setChannelPermissions: ChannelPermissionSetter
): Pick<
  ComponentProps<typeof ForwardToChannel>,
  'blockId' | 'blockName' | 'entity' | 'prepareChannel'
> {
  const prepareChannel = async (
    channelId: string,
    accessLevel: AccessLevel | null
  ) => {
    const granted =
      accessLevel && (await setChannelPermissions(channelId, accessLevel));
    if (!granted)
      throw new Error(
        `Could not share this ${blockAlias === 'pipeline' ? 'pipeline' : 'project'}`
      );
  };
  if (blockAlias === 'external_chat')
    throw new Error('External chats use direct people sharing');
  if (blockAlias === 'pipeline')
    return { blockId: id, blockName: blockAlias, prepareChannel };
  if (blockAlias !== 'initiative')
    return { blockId: id, blockName: blockAlias };
  return {
    entity: { entity_type: 'initiative', entity_id: id },
    prepareChannel,
  };
}

const permissionsBlockResource = createBlockResource(
  () => {
    const isOwner = useIsDocumentOwner();
    return isOwner();
  },
  async () => {
    const id = useBlockId();
    const blockName = useBlockName();
    const itemType = blockNameToItemType(blockName);
    if (itemType === 'email' || itemType === 'call') return;
    return fetchSharePermissions(id, itemType);
  },
  { initialValue: undefined }
);

createBlockEffect(() => {
  const [, { refetch }] = permissionsBlockResource;
  setRefetchArray((prev) => [...prev, refetch]);
  onCleanup(() => {
    setRefetchArray((prev) => prev.filter((r) => r !== refetch));
  });
});

const accessLevelText = (accessLevel?: AccessLevel | null) => {
  const blockName = isInBlock() ? useBlockName() : undefined;
  switch (accessLevel) {
    case 'comment':
      if (blockName === 'md' && !ENABLE_MARKDOWN_COMMENTS) {
        return 'View';
      }
      // An artifact stores "Can use" (change data through the page) as the
      // Comment level.
      if (blockName === 'artifact') {
        return 'Use';
      }
      return 'Comment';
    case 'view':
      return 'View';
    case 'edit':
      return 'Edit';
    case 'owner':
      return 'Owner';
    default:
      return 'Remove Access';
  }
};

const [refetchArray, setRefetchArray] = createSignal<(() => void)[]>([]);
export const refetchDocumentShareButtonResource = () => {
  invalidateSharePermissions();
  refetchArray().forEach((refetch) => refetch());
};

export { getShareDrawerRecipientInput };

interface ShareModalProps extends ManagedDialogProps {
  userPermissions: Permissions;
  blockAlias: ShareBlockType;
  itemType: ShareItemType;
  owner?: string;
  name: string;
  id: string;
  /**
   * Override the entity-only URL with a host view's contextual URL. Resolve to
   * false when nothing was copied, so the copy button shows no check.
   */
  copyLink?: CopyLinkHandler;
  /** Rows for access the host grants outside channels, e.g. collaborators. */
  people?: Component;
  /** Entity-owned controls in the standard link-sharing area. */
  linkSharing?: Component;
  /** Whether `people` lists anyone, for the link-sharing status. */
  hasDirectShares?: boolean;
  directPeopleIds?: readonly string[];
  /** Recipients the send form starts with, such as someone invited from a
   * picker. */
  initialRecipients?: WithCustomUserInput<'user' | 'contact' | 'channel'>[];
  /** The people a send reached by direct message. */
  onDelivered?: (userIds: readonly string[], span: Span) => void;
  /**
   * Why a public link may only grant view, when it may: the public link then
   * offers only "Can view" and says this.
   */
  publicLinkViewOnlyReason?: string;
}

function DmRecipientIcon(props: { channelId: string }) {
  const currentUserId = useUserId();
  const { ids } = useChannelParticipants(() => props.channelId);
  const dmPartnerId = createMemo(() =>
    ids().find((id) => id !== currentUserId())
  );
  return (
    <Show
      when={dmPartnerId()}
      fallback={<UserCircle class="shrink-0 size-4" />}
    >
      {(id) => (
        <UserIcon id={id()} size="sm" isDeleted={false} showTooltip={false} />
      )}
    </Show>
  );
}

function shortName(user: { name: string; email: string }): string {
  const display = user.name || user.email;
  if (display.includes('@')) return display.split('@')[0];
  return display.split(' ')[0];
}

function GroupChannelLabel(props: { channelId: string; fallbackName: string }) {
  const currentUserId = useUserId();
  const { users } = useChannelParticipants(() => props.channelId);
  const others = createMemo(() =>
    users().filter((u) => u.id !== currentUserId())
  );

  const label = createMemo(() => {
    const rest = others();
    if (rest.length === 0) return props.fallbackName;

    const MAX_CHARS = 20;
    const names: string[] = [];
    let charsUsed = 0;

    for (const user of rest) {
      const name = shortName(user);
      const separator = names.length > 0 ? ', ' : '';
      if (charsUsed + separator.length + name.length > MAX_CHARS) break;
      names.push(name);
      charsUsed += separator.length + name.length;
    }

    const remaining = rest.length - names.length;
    const base = names.join(', ');
    if (remaining === 0) return base;
    return `${base} +${remaining} ${remaining === 1 ? 'other' : 'others'}`;
  });

  const tooltipContent = createMemo(() =>
    others()
      .map((u) => u.name || u.email)
      .join(', ')
  );

  return (
    <Show when={others().length > 0} fallback={props.fallbackName}>
      <Tooltip.Root placement="bottom">
        <Tooltip.Trigger as="span" tabIndex={0}>
          {label()}
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>
            <div class="max-w-80 whitespace-normal text-left">
              {tooltipContent()}
            </div>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Show>
  );
}

interface LinkSharingControlsProps {
  editPermissionEnabled?: boolean;
  allowedAccessLevels?: readonly AccessLevel[];
  /** Whether anyone with the link may be offered; artifacts allow team links only. */
  allowPublicLink?: boolean;
  /** Why a public link may only grant view, when it may. */
  publicLinkViewOnlyReason?: string;
  linkShare: LinkShare | null | undefined;
  linkShareAccessLevel: AccessLevel | null | undefined;
  hasExplicitShares: boolean;
  setLinkShareScope: (scope: LinkShareScope) => void;
  setLinkShareAccessLevel: (accessLevel: AccessLevel | null) => void;
  copyLink: CopyLinkHandler;
  teamShare?: TeamShareControls;
  /** The current link setting is still loading; don't show it as off. */
  loading?: boolean;
  unavailable?: boolean;
  error?: boolean;
  retry?: () => void;
}

/** Owner-only explicit team sharing, present only for entity types that support it. */
interface TeamShareControls {
  accessLevel: AccessLevel | null | undefined;
  setAccessLevel: (scope: TeamShareScope) => void;
  /** Noun for the copy, e.g. "document" or "chat". */
  itemNoun: string;
  scopeOptions: ReadonlyArray<{ value: TeamShareScope; label: string }>;
}

function teamShareOnOwnCard(
  itemType: ShareItemType,
  teamShare: TeamShareControls | undefined
): TeamShareControls | undefined {
  return teamShare && isLinkSharingDisabledForItem(itemType)
    ? teamShare
    : undefined;
}

function TeamAccessSection(props: { teamShare: TeamShareControls }) {
  const teamShareScope = () => getTeamShareScope(props.teamShare.accessLevel);

  return (
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex flex-col gap-1">
        <span class="font-medium">Team access</span>
        <p class="text-sm text-ink-muted">
          Share this {props.teamShare.itemNoun} directly with the owner's team.
        </p>
      </div>
      <Dropdown>
        <Dropdown.Trigger
          variant="secondary"
          aria-label="Team access"
          class="min-w-16.75 py-1 pl-2 pr-1 flex items-center gap-1"
        >
          {getTeamShareScopeCopy(teamShareScope())}
          <ChevronDownIcon class="size-4 text-ink-extra-muted" />
        </Dropdown.Trigger>
        <Dropdown.Content portalScope="local">
          <Dropdown.RadioGroup
            aria-label="Team access level"
            value={teamShareScope()}
            onChange={(value) =>
              props.teamShare.setAccessLevel(value as TeamShareScope)
            }
          >
            <For each={props.teamShare.scopeOptions}>
              {(option) => (
                <Dropdown.RadioItem value={option.value}>
                  <span class="flex-1 truncate">{option.label}</span>
                  <Dropdown.ItemIndicator>
                    <CheckIcon class="size-3.5 text-accent" />
                  </Dropdown.ItemIndicator>
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
        </Dropdown.Content>
      </Dropdown>
    </div>
  );
}

function CallChannelAccessNote() {
  return (
    <p class="px-4 pb-3 text-sm text-ink-muted">
      Deleting a shared message does not remove channel access. Remove the
      channel here to revoke access for its members. Other shares and link
      access still apply.
    </p>
  );
}

function SharePermissionsError(props: {
  retry?: () => void;
  cached?: boolean;
}) {
  return (
    <div
      role="alert"
      class="flex items-center justify-between gap-3 p-4 text-sm text-ink-muted"
    >
      <span>
        {props.cached
          ? 'Could not refresh sharing permissions. Showing the last loaded settings.'
          : 'Could not load sharing permissions.'}
      </span>
      <Button variant="secondary" onClick={props.retry}>
        Retry
      </Button>
    </div>
  );
}

function LinkSharingControls(props: LinkSharingControlsProps) {
  const scope = () => getLinkShareScope(props.linkShare);
  const scopeCopy = () => getLinkShareScopeCopy(scope());
  const shareStatus = () =>
    getShareStatus(
      props.linkShare,
      props.hasExplicitShares,
      props.teamShare?.accessLevel
    );

  return (
    <Show
      when={!props.unavailable}
      fallback={<SharePermissionsError retry={props.retry} />}
    >
      <Show when={props.error}>
        <SharePermissionsError retry={props.retry} cached />
      </Show>
      <Show when={!props.loading} fallback={<LinkSharingSkeleton />}>
        <div class="flex flex-col gap-3 p-4 text-sm text-ink">
          <div class="flex flex-wrap items-center justify-between gap-3">
            <div class="flex items-center gap-2">
              <span class="font-medium">{scopeCopy().title}</span>
              <ShareStatusBadge
                label={shareStatus().label}
                tooltip={shareStatus().tooltip}
                private={shareStatus().label === 'Just me'}
              />
            </div>
            <Tabs
              touch="segmented"
              wrap={isMobile()}
              aria-label="Link sharing scope"
              size="sm"
              value={scope()}
              options={
                props.allowPublicLink === false
                  ? LINK_SHARE_SCOPE_OPTIONS.filter(
                      (option) => option.value !== 'PUBLIC'
                    )
                  : LINK_SHARE_SCOPE_OPTIONS
              }
              onChange={props.setLinkShareScope}
            />
          </div>
          <p class="text-sm text-ink-muted">{scopeCopy().description}</p>
          <Show when={scope() === 'PUBLIC' && props.publicLinkViewOnlyReason}>
            {(reason) => <p class="text-sm text-ink-muted">{reason()}</p>}
          </Show>
          <Show when={scope() !== 'NONE'}>
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="flex items-center gap-2 text-ink-muted">
                <span>Access level</span>
                <ShareOptions
                  editPermissionEnabled={props.editPermissionEnabled}
                  allowedAccessLevels={linkShareLevelsForScope(
                    scope(),
                    props.allowedAccessLevels,
                    Boolean(props.publicLinkViewOnlyReason)
                  )}
                  permissions={props.linkShareAccessLevel ?? 'view'}
                  hideNoAccess={true}
                  setPermissions={props.setLinkShareAccessLevel}
                />
              </div>
              <CopyButton
                variant="secondary"
                onClick={() => props.copyLink()}
                icon={<CopyIcon class="size-4" />}
              >
                <span>Copy Link</span>
              </CopyButton>
            </div>
          </Show>
          <Show when={props.teamShare}>
            {(teamShare) => (
              <div class="border-t border-edge-muted pt-3">
                <TeamAccessSection teamShare={teamShare()} />
              </div>
            )}
          </Show>
        </div>
      </Show>
    </Show>
  );
}

function LinkSharingSkeleton() {
  return (
    <Skeleton.Root label="Loading link sharing" class="p-4">
      <div class="flex flex-col gap-3">
        <div class="flex items-center justify-between gap-3">
          <Skeleton.Line size="sm" width={128} />
          <Skeleton.Box radius="full" class="h-7 w-48" />
        </div>
        <Skeleton.Line size="xs" width={256} />
      </div>
    </Skeleton.Root>
  );
}

/**
 * Mounts its children once the dialog around it has painted. The share form's
 * editor and recipient list cost a frame or more to build, and building them
 * inside the click kept the whole dialog from appearing until they were done.
 */
function AfterFirstPaint(props: ParentProps<{ fallback: JSX.Element }>) {
  const [ready, setReady] = createSignal(false);
  onMount(() => {
    let timeout: ReturnType<typeof setTimeout> | undefined;
    // The frame callback runs before that frame paints; the task after it
    // runs once it has.
    const frame = requestAnimationFrame(() => {
      timeout = setTimeout(() => setReady(true));
    });
    onCleanup(() => {
      cancelAnimationFrame(frame);
      clearTimeout(timeout);
    });
  });
  return (
    <Show when={ready()} fallback={props.fallback}>
      {props.children}
    </Show>
  );
}

function ShareFormSkeleton() {
  return (
    <Skeleton.Root label="Loading share form" class="p-4">
      <div class="flex flex-col gap-3">
        <Skeleton.Box radius="full" class="h-8 w-full" />
        <Skeleton.Line size="xs" width={160} />
        <Skeleton.Box radius="xl" class="h-16 w-full" />
      </div>
    </Skeleton.Root>
  );
}

/** Placeholder rows for the channels an item is shared with. */
function RecipientsSkeleton() {
  return (
    <Skeleton.Root label="Loading people with access">
      <div class="grid gap-3">
        <For each={[0, 1]}>
          {() => (
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <Skeleton.Box radius="sm" class="size-4" />
                <Skeleton.Line size="sm" width={128} />
              </div>
              <Skeleton.Line size="xs" width={64} />
            </div>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}

interface MobileShareDrawerProps {
  requests: SharingSource;
  requestLevels: readonly AccessLevel[];
  editPermissionEnabled?: boolean;
  canForward: boolean;
  /** The roster lists only the owner, so it is titled for them alone. */
  ownerOnlyRoster: boolean;
  /** Only the item's owner can stop or restore parent access inheritance. */
  canChangeAccessInheritance: boolean;
  isOpen: boolean;
  setIsOpen: (value: boolean) => void;
  blockAlias: ShareBlockType;
  name: string;
  id: string;
  itemType: ShareItemType;
  owner?: string;
  people?: Component;
  linkSharing?: Component;
  hasDirectShares?: boolean;
  directPeopleIds?: readonly string[];
  userPermissions: Permissions;
  recipients: SharePermissionV2['channelSharePermissions'] | undefined;
  channelNameMap: Map<string, { name: string; type: string }>;
  linkShare: LinkShare | null | undefined;
  linkShareAccessLevel: AccessLevel | null | undefined;
  teamShare?: TeamShareControls;
  permissionsLoading: boolean;
  permissionsUnavailable: boolean;
  permissionsError: boolean;
  refetch: () => void;
  navigateToChannel: (channelId: string) => void;
  removeChannelAccess: (channelId: string) => void;
  setChannelPermissions: ChannelPermissionSetter;
  setLinkShareScope: (scope: LinkShareScope) => void;
  setLinkShareAccessLevel: (accessLevel: AccessLevel | null) => void;
  publicLinkViewOnlyReason?: string;
  copyLink: CopyLinkHandler;
  initialRecipients?: WithCustomUserInput<'user' | 'contact' | 'channel'>[];
  onDelivered?: (userIds: readonly string[], span: Span) => void;
}

function MobileShareDrawer(props: MobileShareDrawerProps) {
  const [activeTab, setActiveTab] = createSignal<string>();

  const wrappedSetOpen = (open: boolean) => {
    props.setIsOpen(open);
    if (!open) {
      setActiveTab(undefined);
    }
  };

  const mobileTabs = createMemo((): UnderlineTabItem[] => {
    const tabs: UnderlineTabItem[] = [{ value: 'share', label: 'Share' }];
    if ((props.recipients?.length ?? 0) > 0 || props.owner)
      tabs.push({
        value: 'people',
        label: props.ownerOnlyRoster ? 'Owner' : 'People',
      });
    if (
      props.linkSharing ||
      (props.userPermissions === Permissions.OWNER &&
        !isLinkSharingDisabledForItem(props.itemType))
    )
      tabs.push({ value: 'link', label: 'Link' });
    if (teamShareOnOwnCard(props.itemType, props.teamShare))
      tabs.push({ value: 'team', label: 'Team' });
    return tabs;
  });

  // Someone to send to was filled in, so Share comes first even with
  // requests waiting for review.
  const reviewFirst = () =>
    !props.initialRecipients?.length &&
    props.requests.state()?.canReview &&
    (props.requests.state()?.pendingCount ?? 0) > 0;
  const effectiveActiveTab = createMemo(() => {
    const tab = activeTab() ?? (reviewFirst() ? 'people' : 'share');
    return mobileTabs().find((t) => t.value === tab) ? tab : 'share';
  });

  const [forwardRef, setForwardRef] = createSignal<{
    handleSubmit: () => void;
    canSubmit: () => boolean;
  }>();

  return (
    <MobileDrawer
      open={props.isOpen}
      onOpenChange={wrappedSetOpen}
      closeOnOutsidePointerStrategy="pointerdown"
      initialFocusEl={getShareDrawerRecipientInput() ?? undefined}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label="Share"
          class="h-[80vh] overflow-y-auto"
        >
          <div class="flex justify-center pt-3 pb-1 shrink-0">
            <div class="w-10 h-1 rounded-full bg-edge-muted" />
          </div>
          <div class="shrink-0 flex items-center justify-between px-3 text-sm font-medium text-ink min-h-11">
            <div class="flex items-center gap-1.5 flex-1 min-w-0">
              <EntityIcon
                targetType={props.blockAlias}
                size="sm"
                class="shrink-0"
              />
              <span class="truncate">{props.name}</span>
            </div>
            <Show when={effectiveActiveTab() === 'share' && props.canForward}>
              <Button
                variant="primary"
                size="sm"
                class="shrink-0 ml-2"
                disabled={!forwardRef()?.canSubmit()}
                onClick={() => forwardRef()?.handleSubmit()}
              >
                Share
              </Button>
            </Show>
          </div>
          <div class="shrink-0 h-9 border-b border-edge-muted px-3 mb-2">
            <UnderlineTabs
              list={mobileTabs()}
              value={effectiveActiveTab()}
              onChange={setActiveTab}
              indicatorPosition="bottom"
            />
          </div>
          {/* Share tab: always mounted to preserve input state */}
          <div
            style={{
              display: effectiveActiveTab() === 'share' ? undefined : 'none',
            }}
          >
            <Show
              when={
                props.itemType === 'external_chat' &&
                props.userPermissions === Permissions.OWNER
              }
              fallback={
                <Show when={!props.canForward}>
                  <p class="px-4 py-3 text-sm text-ink-muted">
                    {RESTRICTED_SHARE_DESCRIPTIONS[props.itemType]}
                  </p>
                </Show>
              }
            >
              <DirectAccessInvite
                source={props.requests}
                description="Invite someone to read this conversation. Sending requires their own connected account."
              />
            </Show>
            <Show when={props.canForward}>
              <AfterFirstPaint fallback={<ShareFormSkeleton />}>
                <ForwardToChannel
                  {...forwardTarget(
                    props.blockAlias,
                    props.id,
                    props.setChannelPermissions
                  )}
                  editPermissionEnabled={props.editPermissionEnabled}
                  ref={(handle) => setForwardRef(handle)}
                  submitPermissionInfo={{
                    setChannelPermissions: (id, accessLevel) =>
                      props.setChannelPermissions(id, accessLevel),
                    userPermissions: props.userPermissions,
                    channelSharePermissions: props.recipients,
                  }}
                  onSubmit={() => props.setIsOpen(false)}
                  refetch={props.refetch}
                  name={props.name}
                  initialRecipients={props.initialRecipients}
                  onDelivered={props.onDelivered}
                  initialAccessLevel={
                    props.itemType === 'email' ? 'edit' : null
                  }
                  allowedAccessLevels={shareLevelsFor(
                    props.itemType,
                    props.blockAlias
                  )}
                />
              </AfterFirstPaint>
            </Show>
            <Show when={!props.canForward}>
              <div class="px-4 py-3">
                <CopyButton
                  variant="secondary"
                  onClick={() => props.copyLink()}
                  icon={<CopyIcon class="size-4" />}
                >
                  <span>Copy Link</span>
                </CopyButton>
              </div>
            </Show>
          </div>
          <Show when={effectiveActiveTab() === 'people'}>
            <Show
              when={
                props.itemType === 'call' &&
                props.userPermissions === Permissions.OWNER &&
                (props.recipients?.length ?? 0) > 0
              }
            >
              <CallChannelAccessNote />
            </Show>
            <AccessRequestError source={props.requests} />
            <PermissionRequestsView source={props.requests} />
            <div class="px-4 pt-3 empty:hidden">
              <AccessInheritanceBanner
                itemType={props.itemType}
                id={props.id}
                open={props.isOpen}
                canChange={props.canChangeAccessInheritance}
                onChanged={props.refetch}
                class="rounded-xl border border-edge-muted px-3.5 py-3"
              />
            </div>
            <div class="grid gap-3 text-ink text-sm select-none py-3 px-4">
              <Show when={props.owner}>
                <div class="flex justify-between">
                  <div class="flex items-center gap-2 overflow-hidden font-medium">
                    <OwnerLabel ownerId={props.owner} viewerLabel="Me" />
                  </div>
                  <div class="flex items-center">
                    <div class="font-medium text-ink-muted text-xs">Owner</div>
                  </div>
                </div>
              </Show>
              <RequestAccessView
                source={props.requests}
                allowedLevels={props.requestLevels}
              />
              <DirectAccessView
                source={props.requests}
                exclude={props.directPeopleIds}
              />
              <Dynamic component={props.people} />
              <Show when={props.permissionsLoading}>
                <RecipientsSkeleton />
              </Show>
              <Show when={props.permissionsError}>
                <SharePermissionsError
                  retry={props.refetch}
                  cached={!props.permissionsUnavailable}
                />
              </Show>
              <For each={props.recipients || []}>
                {(recipient) => (
                  <div class="flex justify-between">
                    <div
                      class="flex items-center gap-2 overflow-hidden"
                      onClick={() =>
                        props.navigateToChannel(recipient.channel_id)
                      }
                    >
                      <Switch fallback={<UsersIcon class="shrink-0 size-4" />}>
                        <Match
                          when={
                            props.channelNameMap.get(recipient.channel_id)
                              ?.type === 'direct_message'
                          }
                        >
                          <DmRecipientIcon channelId={recipient.channel_id} />
                        </Match>
                        <Match
                          when={props.channelNameMap.get(recipient.channel_id)}
                        >
                          <UsersIcon class="shrink-0 size-4" />
                        </Match>
                      </Switch>
                      <div class="font-medium truncate">
                        <Show
                          when={
                            props.itemType === 'email'
                              ? !props.channelNameMap.get(recipient.channel_id)
                                  ?.name
                              : props.channelNameMap.get(recipient.channel_id)
                                  ?.type !== 'direct_message'
                          }
                          fallback={
                            props.channelNameMap.get(recipient.channel_id)
                              ?.name || 'Conversation'
                          }
                        >
                          <GroupChannelLabel
                            channelId={recipient.channel_id}
                            fallbackName={
                              props.channelNameMap.get(recipient.channel_id)
                                ?.name || 'Conversation'
                            }
                          />
                        </Show>
                      </div>
                      <Show when={props.itemType === 'form'}>
                        <span class="shrink-0 text-xs text-ink-muted">
                          Can respond (channel)
                        </span>
                      </Show>
                    </div>
                    <div class="flex items-center">
                      <ShareOptions
                        editPermissionEnabled={props.editPermissionEnabled}
                        allowedAccessLevels={shareLevelsFor(
                          props.itemType,
                          props.blockAlias
                        )}
                        disabled={props.userPermissions !== Permissions.OWNER}
                        permissions={recipient.access_level}
                        setPermissions={(accessLevel) => {
                          if (accessLevel === null) {
                            props.removeChannelAccess(recipient.channel_id);
                          } else if (accessLevel !== recipient.access_level) {
                            fireAndForget(
                              props.setChannelPermissions(
                                recipient.channel_id,
                                accessLevel
                              ),
                              'share-modal'
                            );
                          }
                        }}
                      />
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
          <Show when={effectiveActiveTab() === 'link'}>
            <Show
              when={props.linkSharing}
              fallback={
                <LinkSharingControls
                  allowedAccessLevels={linkShareLevelsFor(
                    props.itemType,
                    props.blockAlias
                  )}
                  allowPublicLink={props.blockAlias !== 'artifact'}
                  publicLinkViewOnlyReason={props.publicLinkViewOnlyReason}
                  loading={props.permissionsLoading}
                  unavailable={props.permissionsUnavailable}
                  error={props.permissionsError}
                  retry={props.refetch}
                  editPermissionEnabled={props.editPermissionEnabled}
                  linkShare={props.linkShare}
                  linkShareAccessLevel={props.linkShareAccessLevel}
                  hasExplicitShares={
                    (props.recipients?.length ?? 0) > 0 ||
                    !!props.hasDirectShares
                  }
                  setLinkShareScope={props.setLinkShareScope}
                  setLinkShareAccessLevel={props.setLinkShareAccessLevel}
                  copyLink={props.copyLink}
                  teamShare={props.teamShare}
                />
              }
            >
              <div class="p-4">
                <Dynamic component={props.linkSharing} />
              </div>
            </Show>
          </Show>
          <Show
            when={
              effectiveActiveTab() === 'team'
                ? teamShareOnOwnCard(props.itemType, props.teamShare)
                : undefined
            }
          >
            {(teamShare) => (
              <div class="p-4 text-sm text-ink">
                <TeamAccessSection teamShare={teamShare()} />
              </div>
            )}
          </Show>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

export function ShareModal(props: ShareModalProps) {
  const requests = useShareRequests(
    () => shareEntity(props.itemType, props.id),
    () => props.open
  );
  const requestLevels = () =>
    (requests.state()?.supportedLevels ?? []).filter(
      (level) =>
        !(props.blockAlias === 'pdf' && level === 'edit') &&
        !(
          ['md', 'task', 'snippet', 'skill'].includes(props.blockAlias) &&
          ((level === 'comment' && !ENABLE_MARKDOWN_COMMENTS) ||
            (level === 'edit' && !ENABLE_MARKDOWN_LIVE_COLLABORATION))
        )
    );
  const navigate = useNavigate();
  const analytics = useAnalytics();
  const currentTeamQuery = useCurrentTeamQuery();
  const callRecordQuery = useCallRecordQuery(() =>
    props.itemType === 'call' ? props.id : ''
  );
  // A block can open Share for another entity it shows. Only reuse the
  // enclosing block's permissions when the dialog is sharing that same entity.
  const enclosingBlockId = useMaybeBlockId();
  const isBlockContext = () =>
    !!enclosingBlockId &&
    enclosingBlockId === props.id &&
    props.itemType !== 'email' &&
    props.itemType !== 'call' &&
    props.itemType !== 'agent_session' &&
    props.itemType !== 'initiative' &&
    props.itemType !== 'crm_pipeline' &&
    props.itemType !== 'external_chat';
  // The block resource resolves only under its block's owner, so take it here:
  // handlers and code after an await read it with no owner.
  const [blockPermissions, blockPermissionActions] = enclosingBlockId
    ? permissionsBlockResource
    : [undefined, undefined];
  // Outside a block the dialog reads a cached query, which the Share trigger
  // warms on hover, so it opens with the roster already in hand.
  const queryClient = useQueryClient();
  const fallbackPermissionsQuery = useQuery(() => ({
    ...sharePermissionsQueryOptions(props.id, props.itemType),
    enabled:
      !isBlockContext() &&
      !!props.id &&
      (!['email', 'call'].includes(props.itemType) ||
        (props.open && props.userPermissions === Permissions.OWNER)),
  }));
  const sharePermission = () => {
    if (
      ['email', 'call'].includes(props.itemType) &&
      props.userPermissions !== Permissions.OWNER
    )
      return undefined;
    if (isBlockContext()) {
      const result = blockPermissions?.latest;
      return result && !result.isErr() ? result.value : undefined;
    }
    return fallbackPermissionsQuery.isPending
      ? undefined
      : (fallbackPermissionsQuery.data ?? undefined);
  };
  const permissionsLoading = () =>
    isBlockContext()
      ? !!blockPermissions?.loading && !blockPermissions.latest
      : fallbackPermissionsQuery.isLoading;
  const permissionsError = () =>
    props.itemType === 'call' && fallbackPermissionsQuery.isError;
  const permissionsUnavailable = () => permissionsError() && !sharePermission();
  const refetch = async () => {
    if (isBlockContext()) {
      await blockPermissionActions?.refetch();
      return;
    }
    // A change made while the first read is in flight must not settle on
    // that read's stale result.
    if (fallbackPermissionsQuery.isFetching) {
      await queryClient.cancelQueries({
        queryKey: sharePermissionsQueryOptions(props.id, props.itemType)
          .queryKey,
      });
    }
    await fallbackPermissionsQuery.refetch();
  };
  const userId = useUserId();
  // Like a document, a pipeline is shared by anyone who can edit it. Only its
  // owner changes team access, which `teamShareControls` still requires.
  const canSharePipeline = () =>
    props.userPermissions === Permissions.OWNER ||
    props.userPermissions === Permissions.CAN_EDIT;
  const canForward = () =>
    props.itemType === 'external_chat'
      ? false
      : props.itemType === 'crm_pipeline'
        ? canSharePipeline()
        : !RESTRICTED_SHARE_DESCRIPTIONS[props.itemType] ||
          (Boolean(userId()) && props.owner === userId());
  const userPermissions = () =>
    props.itemType === 'agent_session' && !canForward()
      ? Permissions.CAN_VIEW
      : props.userPermissions;
  /** Who manages people and channels: pipeline editors do, as owners do. */
  const recipientPermissions = () =>
    props.itemType === 'crm_pipeline' && canSharePipeline()
      ? Permissions.OWNER
      : userPermissions();
  const directSharingOwner = () =>
    props.itemType === 'external_chat' &&
    props.userPermissions === Permissions.OWNER;
  const editPermissionEnabled = () => {
    if (props.itemType === 'agent_session' || props.itemType === 'email')
      return true;
    if (
      props.itemType === 'document' &&
      props.blockAlias !== 'external_chat' &&
      resolveBlockAlias(props.blockAlias) === 'md'
    )
      return ENABLE_MARKDOWN_LIVE_COLLABORATION;
    return undefined;
  };

  const [recipientScrollRef, setRecipientScrollRef] =
    createSignal<HTMLElement>();

  const copyEntityLink = useCopyLink();

  const copyLink = createCallback(() => {
    if (props.copyLink) return props.copyLink();
    return copyEntityLink(shareUrl(props.blockAlias, props.id));
  });

  const sharedChannels = createMemo(
    () =>
      props.itemType === 'email' ? [] : sharedChannelIds(sharePermission()),
    undefined,
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, i) => id === b[i]),
    }
  );
  const channelNamesQuery = useQuery(() =>
    shareChannelNamesQueryOptions(sharedChannels())
  );

  // Create a map of channel IDs to channel names
  const channelNameMap = createMemo(() => {
    const permission = sharePermission();
    if (permission && 'threadChannelShares' in permission) {
      return new Map(
        permission.threadChannelShares.map((share) => [
          share.channel_id,
          { name: share.channel_name ?? '', type: share.channel_type },
        ])
      );
    }
    const data = channelNamesQuery.isPending
      ? undefined
      : channelNamesQuery.data;
    const map = new Map();
    if (!data) return map;

    data.previews.forEach((preview) => {
      if (preview.type === 'access') {
        map.set(preview.channel_id, {
          name: preview.channel_name,
          type: preview.channel_type,
        });
      }
    });

    return map;
  });

  const recipients = createMemo(
    () => sharePermission()?.channelSharePermissions
  );

  // A viewer who does not own the item cannot read its other grants, so the
  // roster is just the owner and must not be titled as the full audience.
  const ownerOnlyRoster = () =>
    !!props.owner &&
    props.owner !== userId() &&
    (recipients()?.length ?? 0) === 0 &&
    !props.hasDirectShares;

  // Only the item's owner gets the inheritance toggle. Drive rows open this
  // modal as owner for everyone, so a known owner id decides. The server also
  // lets a parent folder's owner change it, but stopping would remove the
  // inherited grant that gives them access, and they couldn't restore it.
  const canChangeAccessInheritance = () => {
    if (userPermissions() !== Permissions.OWNER) return false;
    const owner = props.owner ?? requests.state()?.owner;
    return !owner || owner === userId();
  };

  // Function to navigate to a channel
  const navigateToChannel = createCallback((channelId: string) => {
    navigate(`/channel/${channelId}`);
    props.onOpenChange(false); // Close the dialog after navigation
  });

  const removeChannelAccess = createCallback(async (channelId: string) => {
    if (recipientPermissions() !== Permissions.OWNER) return;
    // An external chat reaches a channel only by mention; its owner revokes it.
    if (props.itemType === 'external_chat') {
      const result = await updateExternalChatPermissions(props.id, {
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        fireAndForget(refetch(), 'share-modal');
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    } else if (usesGraphqlSharePolicy(props.itemType)) {
      const result = await updateEntitySharePolicy(props.itemType, props.id, {
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        fireAndForget(refetch(), 'share-modal');
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    } else if (props.itemType === 'crm_pipeline') {
      const result = await updatePipelineSharePermissions(props.id, {
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        fireAndForget(refetch(), 'share-modal');
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    } else if (props.itemType === 'agent_session') {
      const result = await updateAgentSessionSharePermissions(props.id, {
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        fireAndForget(refetch(), 'share-modal');
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    } else if (props.itemType === 'initiative') {
      const result = await updateInitiativeSharePermissions(props.id, {
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        fireAndForget(refetch(), 'share-modal');
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
        console.error(result);
      }
    } else if (props.itemType === 'database') {
      const result = await updateDatabaseSharePermissions({
        id: props.id,
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        await refetch();
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    } else if (props.itemType === 'form') {
      const result = await updateFormSharePermissions({
        id: props.id,
        channelSharePermissions: [{ operation: 'remove', channelId }],
      });
      if (result.isOk()) {
        await refetch();
      } else {
        toast.alert('Failed to remove channel access', {
          subtext: 'Please try again',
        });
      }
    }
  });

  const setChannelPermissions = createCallback(
    async (channelId: string, accessLevel: AccessLevel) => {
      if (
        recipientPermissions() !== Permissions.OWNER ||
        props.itemType === 'external_chat'
      )
        return;

      let result:
        | Result<any, ResultError<any>[]>
        | Result<void, ResultError<any>[]>
        | null = null;
      if (usesGraphqlSharePolicy(props.itemType)) {
        result = await updateEntitySharePolicy(props.itemType, props.id, {
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      } else if (props.itemType === 'crm_pipeline') {
        result = await updatePipelineSharePermissions(props.id, {
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      } else if (props.itemType === 'agent_session') {
        result = await updateAgentSessionSharePermissions(props.id, {
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      } else if (props.itemType === 'initiative') {
        result = await updateInitiativeSharePermissions(props.id, {
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      } else if (props.itemType === 'database') {
        result = await updateDatabaseSharePermissions({
          id: props.id,
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      } else if (props.itemType === 'form') {
        result = await updateFormSharePermissions({
          id: props.id,
          channelSharePermissions: [
            { operation: 'replace', accessLevel, channelId },
          ],
        });
      }

      if (result && result.isOk()) {
        fireAndForget(refetch(), 'share-modal');

        analytics.track('share_entity', {
          entityType: props.itemType,
          entityId: props.id,
          shareMethod: 'channel',
          accessLevel,
        });
        return true;
      } else {
        toast.alert('Failed to change channel access', {
          subtext: 'Please try again',
        });
        console.error(result);
        return false;
      }
    }
  );

  const linkShare = createMemo(() => sharePermission()?.linkShare);

  const linkShareAccessLevel = createMemo(
    () => sharePermission()?.linkShareAccessLevel
  );

  const teamShareAccessLevel = createMemo(() => {
    if (props.itemType === 'call') {
      if (!callRecordQuery.isSuccess) return;
      const record = callRecordQuery.data;
      if (!record) return;
      return sharePermissionFromCallRecord(record).teamShareAccessLevel;
    }
    return sharePermission()?.teamShareAccessLevel;
  });

  const updateTeamSharePermissions = createCallback(
    async (sharePermission: TeamSharePayload) => {
      if (userPermissions() !== Permissions.OWNER || !canShareWithTeam()) {
        return;
      }
      const shared =
        getTeamShareScope(sharePermission.teamShareAccessLevel) !== 'NONE';

      let result: Result<unknown, ResultError<any>[]>;
      if (props.itemType === 'external_chat') {
        result = await updateExternalChatPermissions(props.id, sharePermission);
      } else if (
        props.itemType !== 'call' &&
        usesGraphqlSharePolicy(props.itemType)
      ) {
        result = await updateEntitySharePolicy(
          props.itemType,
          props.id,
          sharePermission
        );
      } else if (props.itemType === 'crm_pipeline') {
        result = await updatePipelineTeamShare(props.id, shared);
      } else if (props.itemType === 'agent_session') {
        result = await updateAgentSessionSharePermissions(
          props.id,
          sharePermission
        );
      } else if (props.itemType === 'initiative') {
        result = await updateInitiativeSharePermissions(
          props.id,
          sharePermission
        );
      } else if (props.itemType === 'call') {
        result = await updateCallTeamShare(props.id, shared);
      } else if (props.itemType === 'database') {
        result = await updateDatabaseSharePermissions({
          id: props.id,
          ...sharePermission,
        });
      } else {
        return;
      }
      if (result.isErr()) {
        toast.alert('Failed to change team access', {
          subtext: 'Please try again',
        });
        console.error(result);
        return;
      }

      fireAndForget(refetch(), 'share-modal');
      const scope = getTeamShareScope(sharePermission.teamShareAccessLevel);
      if (props.itemType === 'call') {
        setCallRecordTeamShareCache(props.id, shared);
      }
      if (scope === 'NONE') return;

      analytics.track('share_entity', {
        entityType: props.itemType,
        entityId: props.id,
        shareMethod: 'team',
        accessLevel: scope,
      });
    }
  );

  const setTeamShareAccessLevel = createCallback((scope: TeamShareScope) => {
    return updateTeamSharePermissions(buildTeamSharePayload(scope));
  });

  const canShareWithTeam = () =>
    isTeamShareSupportedForItem(props.itemType) &&
    (props.itemType !== 'call' ||
      (callRecordQuery.isSuccess && isCallTeamShareable(callRecordQuery.data)));

  // Calls read team access from their record; everything else waits for its
  // permissions so the control never shows "None" before the real level.
  const teamShareControls = (): TeamShareControls | undefined =>
    canShareWithTeam() &&
    (props.itemType === 'call' || !permissionsLoading()) &&
    userPermissions() === Permissions.OWNER &&
    currentTeamQuery.isSuccess &&
    currentTeamQuery.data
      ? {
          accessLevel: teamShareAccessLevel(),
          setAccessLevel: setTeamShareAccessLevel,
          itemNoun:
            props.blockAlias === 'snippet'
              ? 'snippet'
              : getShareItemNoun(props.itemType),
          scopeOptions: teamShareScopeOptionsForItem(props.itemType),
        }
      : undefined;

  const updateLinkSharePermissions = createCallback(
    async (sharePermission: LinkSharePayload) => {
      if (userPermissions() !== Permissions.OWNER) return;
      const scope = getLinkShareScope(sharePermission.linkShare);
      let result: Result<any, ResultError<any>[]> | undefined;

      if (props.itemType === 'external_chat') {
        result = await updateExternalChatPermissions(props.id, sharePermission);
      } else if (usesGraphqlSharePolicy(props.itemType)) {
        result = await updateEntitySharePolicy(
          props.itemType,
          props.id,
          sharePermission
        );
      } else if (props.itemType === 'agent_session') {
        result = await updateAgentSessionSharePermissions(
          props.id,
          sharePermission
        );
      } else if (props.itemType === 'initiative') {
        result = await updateInitiativeSharePermissions(
          props.id,
          sharePermission
        );
      }

      const entityLabel = getShareItemNoun(props.itemType);
      if (!result || result.isErr()) {
        toast.alert(`Failed to change ${entityLabel} access`, {
          subtext: 'Please try again',
        });
        console.error(result);
        return;
      }

      fireAndForget(refetch(), 'share-modal');
      if (scope === 'NONE') return;

      const effectiveAccessLevel =
        sharePermission.linkShareAccessLevel ?? 'view';

      analytics.track('share_entity', {
        entityType: props.itemType,
        entityId: props.id,
        shareMethod: scope === 'PUBLIC' ? 'public_link' : 'team_link',
        accessLevel: effectiveAccessLevel,
        linkShare: scope,
      });
    }
  );

  const setLinkShareScope = createCallback((scope: LinkShareScope) => {
    const sharePermission = capPublicLinkLevel(
      buildLinkShareScopePayload(
        getLinkShareScope(linkShare()),
        scope,
        linkShareAccessLevel()
      ),
      Boolean(props.publicLinkViewOnlyReason)
    );
    return updateLinkSharePermissions(sharePermission);
  });

  const setLinkShareAccessLevel = createCallback(
    (accessLevel: AccessLevel | null) => {
      const scope = getLinkShareScope(linkShare());
      if (scope === 'NONE' || accessLevel === null) {
        return;
      }
      return updateLinkSharePermissions(
        buildLinkSharePayload(scope, accessLevel)
      );
    }
  );

  return (
    <Show
      when={!isMobile()}
      fallback={
        <MobileShareDrawer
          initialRecipients={props.initialRecipients}
          onDelivered={props.onDelivered}
          requests={requests}
          requestLevels={requestLevels()}
          directPeopleIds={props.directPeopleIds}
          editPermissionEnabled={editPermissionEnabled()}
          canForward={canForward()}
          ownerOnlyRoster={ownerOnlyRoster()}
          canChangeAccessInheritance={canChangeAccessInheritance()}
          isOpen={props.open}
          setIsOpen={props.onOpenChange}
          blockAlias={props.blockAlias}
          name={props.name}
          id={props.id}
          itemType={props.itemType}
          owner={props.owner ?? requests.state()?.owner ?? undefined}
          people={props.people}
          linkSharing={props.linkSharing}
          hasDirectShares={
            props.hasDirectShares || requests.grants().length > 0
          }
          userPermissions={recipientPermissions()}
          recipients={recipients()}
          channelNameMap={channelNameMap()}
          linkShare={linkShare()}
          linkShareAccessLevel={linkShareAccessLevel()}
          teamShare={teamShareControls()}
          permissionsLoading={permissionsLoading()}
          permissionsUnavailable={permissionsUnavailable()}
          permissionsError={permissionsError()}
          refetch={refetch}
          navigateToChannel={navigateToChannel}
          removeChannelAccess={removeChannelAccess}
          setChannelPermissions={setChannelPermissions}
          setLinkShareScope={setLinkShareScope}
          setLinkShareAccessLevel={setLinkShareAccessLevel}
          publicLinkViewOnlyReason={props.publicLinkViewOnlyReason}
          copyLink={copyLink}
        />
      }
    >
      <ShareDialogFrame open={props.open} onOpenChange={props.onOpenChange}>
        {/* Card 1: Share form — gradient border */}
        <Panel
          depth={2}
          hideBorder
          class="elevated-surface rounded-[24px] bg-dialog"
        >
          <Panel.Header class="px-4">
            <ShareDialogTitle
              icon={
                <EntityIcon
                  targetType={props.blockAlias}
                  size="sm"
                  class="shrink-0"
                />
              }
              name={props.name}
            />
          </Panel.Header>
          <Panel.Body>
            <Show when={!canForward() && !directSharingOwner()}>
              <p class="px-4 py-3 text-sm text-ink-muted">
                {RESTRICTED_SHARE_DESCRIPTIONS[props.itemType]}
              </p>
            </Show>
            <Show when={directSharingOwner()}>
              <DirectAccessInvite
                source={requests}
                description="Invite someone to read this conversation. Sending requires their own connected account."
              />
            </Show>
            <Show when={canForward()}>
              <AfterFirstPaint fallback={<ShareFormSkeleton />}>
                <ForwardToChannel
                  {...forwardTarget(
                    props.blockAlias,
                    props.id,
                    setChannelPermissions
                  )}
                  editPermissionEnabled={editPermissionEnabled()}
                  submitPermissionInfo={{
                    setChannelPermissions: (id, accessLevel) =>
                      setChannelPermissions(id, accessLevel),
                    userPermissions: recipientPermissions(),
                    channelSharePermissions: recipients(),
                  }}
                  onSubmit={() => props.onOpenChange(false)}
                  onCancel={() => props.onOpenChange(false)}
                  refetch={refetch}
                  name={props.name}
                  initialRecipients={props.initialRecipients}
                  onDelivered={props.onDelivered}
                  initialAccessLevel={
                    props.itemType === 'email' ? 'edit' : null
                  }
                  allowedAccessLevels={shareLevelsFor(
                    props.itemType,
                    props.blockAlias
                  )}
                />
              </AfterFirstPaint>
            </Show>
            <Show when={!canForward()}>
              <div class="flex justify-end px-4 py-3">
                <CopyButton
                  variant="secondary"
                  onClick={() => copyLink()}
                  icon={<CopyIcon class="size-4" />}
                >
                  <span>Copy Link</span>
                </CopyButton>
              </div>
            </Show>
          </Panel.Body>
        </Panel>

        <AccessRequestError source={requests} />
        <AccessInheritanceBanner
          itemType={props.itemType}
          id={props.id}
          open={props.open}
          canChange={canChangeAccessInheritance()}
          onChanged={() => fireAndForget(refetch(), 'share-modal')}
          class="elevated-surface rounded-[24px] bg-dialog px-4 py-3.5"
        />
        <Show
          when={
            requests.state()?.canReview &&
            (requests.state()?.pendingCount ?? 0) > 0
          }
        >
          <Panel
            depth={2}
            hideBorder
            class="elevated-surface rounded-[24px] bg-dialog"
          >
            <Panel.Body>
              <PermissionRequestsView source={requests} />
            </Panel.Body>
          </Panel>
        </Show>

        {/* Card 2: Recipients — plain border */}
        <Show
          when={
            (recipients()?.length ?? 0) > 0 ||
            !!(props.owner ?? requests.state()?.owner) ||
            permissionsLoading()
          }
        >
          <Panel
            depth={2}
            hideBorder
            class="elevated-surface rounded-[24px] bg-dialog"
          >
            <Panel.Header class="px-4">
              <span class="text-sm font-medium">
                <Show when={!ownerOnlyRoster()} fallback="Owner">
                  People with access to this {getShareItemNoun(props.itemType)}
                </Show>
              </span>
            </Panel.Header>
            <Panel.Body class="text-ink">
              <Show
                when={
                  props.itemType === 'call' &&
                  props.userPermissions === Permissions.OWNER &&
                  (recipients()?.length ?? 0) > 0
                }
              >
                <CallChannelAccessNote />
              </Show>
              <div class="relative">
                <ScrollIndicators
                  scrollRef={recipientScrollRef}
                  noBorderStart
                  noBorderEnd
                />
                <CustomScrollbar scrollContainer={recipientScrollRef} />
                <div
                  class="overflow-y-auto scrollbar-hidden max-h-[calc(27vh-40px)]"
                  ref={setRecipientScrollRef}
                >
                  <div class="grid gap-3 text-ink text-sm select-none p-4">
                    <Show when={props.owner ?? requests.state()?.owner}>
                      <div class="flex justify-between">
                        <div class="flex items-center gap-2 overflow-hidden font-medium">
                          <OwnerLabel
                            ownerId={
                              props.owner ??
                              requests.state()?.owner ??
                              undefined
                            }
                            viewerLabel="Me"
                          />
                        </div>
                        <div class="flex items-center">
                          <div class="font-medium text-ink-muted text-xs">
                            Owner
                          </div>
                        </div>
                      </div>
                    </Show>
                    <RequestAccessView
                      source={requests}
                      allowedLevels={requestLevels()}
                    />
                    <DirectAccessView
                      source={requests}
                      exclude={props.directPeopleIds}
                    />
                    <Dynamic component={props.people} />
                    <Show when={permissionsLoading()}>
                      <RecipientsSkeleton />
                    </Show>
                    <Show when={permissionsError()}>
                      <SharePermissionsError
                        retry={refetch}
                        cached={!permissionsUnavailable()}
                      />
                    </Show>
                    <For each={recipients() || []}>
                      {(recipient) => (
                        <div class="flex justify-between">
                          <div
                            class="flex items-center gap-2 overflow-hidden"
                            onClick={() =>
                              navigateToChannel(recipient.channel_id)
                            }
                          >
                            <Switch
                              fallback={<UsersIcon class="shrink-0 size-4" />}
                            >
                              <Match
                                when={
                                  channelNameMap().get(recipient.channel_id)
                                    ?.type === 'direct_message'
                                }
                              >
                                <DmRecipientIcon
                                  channelId={recipient.channel_id}
                                />
                              </Match>
                              <Match
                                when={channelNameMap().get(
                                  recipient.channel_id
                                )}
                              >
                                <UsersIcon class="shrink-0 size-4" />
                              </Match>
                            </Switch>
                            <div class="font-medium truncate">
                              <Show
                                when={
                                  props.itemType === 'email'
                                    ? !channelNameMap().get(
                                        recipient.channel_id
                                      )?.name
                                    : channelNameMap().get(recipient.channel_id)
                                        ?.type !== 'direct_message'
                                }
                                fallback={
                                  channelNameMap().get(recipient.channel_id)
                                    ?.name || 'Conversation'
                                }
                              >
                                <GroupChannelLabel
                                  channelId={recipient.channel_id}
                                  fallbackName={
                                    channelNameMap().get(recipient.channel_id)
                                      ?.name || 'Conversation'
                                  }
                                />
                              </Show>
                            </div>
                            <Show when={props.itemType === 'form'}>
                              <span class="shrink-0 text-xs text-ink-muted">
                                Can respond (channel)
                              </span>
                            </Show>
                          </div>
                          <div class="flex items-center">
                            <ShareOptions
                              editPermissionEnabled={editPermissionEnabled()}
                              allowedAccessLevels={shareLevelsFor(
                                props.itemType,
                                props.blockAlias
                              )}
                              disabled={
                                recipientPermissions() !== Permissions.OWNER
                              }
                              permissions={recipient.access_level}
                              setPermissions={(accessLevel) => {
                                if (accessLevel === null) {
                                  fireAndForget(
                                    removeChannelAccess(recipient.channel_id),
                                    'share-modal'
                                  );
                                } else if (
                                  accessLevel !== recipient.access_level
                                ) {
                                  fireAndForget(
                                    setChannelPermissions(
                                      recipient.channel_id,
                                      accessLevel
                                    ),
                                    'share-modal'
                                  );
                                }
                              }}
                            />
                          </div>
                        </div>
                      )}
                    </For>
                  </div>
                </div>
              </div>
            </Panel.Body>
          </Panel>
        </Show>

        {/* Card 3: Link sharing — plain border */}
        <Show
          when={
            props.linkSharing ||
            (userPermissions() === Permissions.OWNER &&
              !isLinkSharingDisabledForItem(props.itemType))
          }
        >
          <Panel
            depth={2}
            hideBorder
            class="elevated-surface rounded-[24px] bg-dialog"
          >
            <Panel.Body>
              <Show
                when={props.linkSharing}
                fallback={
                  <LinkSharingControls
                    allowedAccessLevels={shareLevelsFor(
                      props.itemType,
                      props.blockAlias
                    )}
                    loading={permissionsLoading()}
                    unavailable={permissionsUnavailable()}
                    error={permissionsError()}
                    retry={refetch}
                    editPermissionEnabled={editPermissionEnabled()}
                    linkShare={linkShare()}
                    linkShareAccessLevel={linkShareAccessLevel()}
                    hasExplicitShares={
                      (recipients()?.length ?? 0) > 0 ||
                      !!props.hasDirectShares ||
                      requests.grants().length > 0
                    }
                    setLinkShareScope={setLinkShareScope}
                    setLinkShareAccessLevel={setLinkShareAccessLevel}
                    publicLinkViewOnlyReason={props.publicLinkViewOnlyReason}
                    copyLink={copyLink}
                    teamShare={teamShareControls()}
                  />
                }
              >
                <div class="p-4">
                  <Dynamic component={props.linkSharing} />
                </div>
              </Show>
            </Panel.Body>
          </Panel>
        </Show>
        <Show when={teamShareOnOwnCard(props.itemType, teamShareControls())}>
          {(teamShare) => (
            <Panel
              depth={2}
              hideBorder
              class="elevated-surface rounded-[24px] bg-dialog"
            >
              <Panel.Body>
                <div class="p-4 text-sm text-ink">
                  <TeamAccessSection teamShare={teamShare()} />
                </div>
              </Panel.Body>
            </Panel>
          )}
        </Show>
      </ShareDialogFrame>
    </Show>
  );
}

function pendingRequestsLabel(count: number) {
  return count === 1
    ? '1 pending permission request'
    : `${count} pending permission requests`;
}

export function ShareTrigger(props: {
  onClick: () => void;
  id?: string;
  blockType?: ShareBlockType;
  hotkeyScope?: string;
  copyLink?: CopyLinkHandler;
  size?: 'sm' | 'md';
  /** Compact mobile headers keep Copy link in the title drawer. */
  showCopyLink?: boolean;
  disabled?: boolean;
}) {
  const isAuthenticated = useIsAuthenticated();
  const inBlock = isInBlock();
  // Taken during setup: the hover and focus handlers below run with no owner.
  const [blockPermissions] = inBlock ? permissionsBlockResource : [undefined];
  const contextualBlockType =
    props.blockType === undefined
      ? inBlock
        ? useBlockAliasedName()
        : useMaybeBlockAliasedName()
      : undefined;
  const contextualBlockId =
    props.id === undefined
      ? inBlock
        ? useBlockId()
        : useMaybeBlockId()
      : undefined;
  const analytics = useAnalytics();

  const blockType = (): ShareBlockType => {
    const type = props.blockType ?? contextualBlockType;
    if (type) return type;
    throw new Error('<ShareTrigger> requires an explicit block type');
  };
  const blockId = (): string => {
    const id = props.id ?? contextualBlockId;
    if (id) return id;
    throw new Error('<ShareTrigger> requires an explicit block id');
  };

  const itemType = (): ShareItemType => {
    const type = blockType();
    return type === 'initiative' || type === 'external_chat'
      ? type
      : blockNameToItemType(type);
  };

  // Hovering or focusing Share loads what the dialog shows first, so a click
  // opens it with its roster instead of waiting on the network.
  const warmShareDialog = () => {
    if (
      props.disabled ||
      !isAuthenticated() ||
      ['email', 'call'].includes(itemType())
    )
      return;
    if (inBlock) {
      const result = blockPermissions?.latest;
      fireAndForget(
        prefetchShareChannelNames(
          sharedChannelIds(result && !result.isErr() ? result.value : undefined)
        ),
        'share-modal'
      );
      return;
    }
    fireAndForget(
      prefetchSharePermissions(blockId(), itemType()),
      'share-modal'
    );
  };

  const panel = useSplitPanel();
  const requests = useShareRequestTrigger({
    entity: () =>
      props.disabled ? undefined : shareEntity(itemType(), blockId()),
    active: () =>
      !props.disabled &&
      !panel?.isInlinePreview &&
      (panel?.isPanelActive() ?? false),
    open: () => {
      if (!props.disabled) props.onClick();
    },
  });

  onMount(() => {
    const scopeId =
      props.hotkeyScope ?? (inBlock ? blockHotkeyScopeSignal.get() : undefined);
    if (!scopeId) return;

    const registration = registerHotkey({
      keyDownHandler: () => {
        if (props.disabled) return false;
        if (!isAuthenticated()) {
          openLoginModal();
        } else {
          analytics.track('share_menu_open', { blockType: blockType() });
          requests.open();
        }
        return true;
      },
      hotkeyToken: TOKENS.block.share,
      runWithInputFocused: true,
      scopeId,
      description: 'Share',
      hotkey: 'cmd+s',
    });
    onCleanup(() => registration.dispose());
  });

  const copyEntityLink = useCopyLink();

  const copyLink = createCallback(() => {
    if (props.disabled) return false;
    if (props.copyLink) return props.copyLink();
    const result = copyEntityLink(shareUrl(blockType(), blockId()));
    analytics.track('copy_share_link', { blockType: blockType() });
    return result;
  });

  const ShareLinkAction = createMemo(() => ({
    action: (e: MouseEvent | KeyboardEvent) => {
      e.stopPropagation();
      return copyLink();
    },
    icon: IconLink,
  }));

  const shareStatus = createMemo(() => {
    if (blockType() === 'agent' || !inBlock) return;
    const result = blockPermissions?.latest;
    if (!result || result.isErr()) return;

    const sharePermission = result.value;
    return getShareStatus(
      sharePermission.linkShare,
      (sharePermission.channelSharePermissions?.length ?? 0) > 0,
      sharePermission.teamShareAccessLevel
    );
  });
  const iconSize = () =>
    isTouchDevice() || props.size === 'md' ? 'icon-md' : 'icon-sm';
  // The entity's own link updates recipients' access when sent in a message;
  // say so where the old toast did, on desktop only. Restricted items' links
  // grant no access, so they skip the note.
  const copyLinkTooltip = () =>
    isTouchDevice() ||
    props.copyLink ||
    blockType() === 'agent' ||
    RESTRICTED_SHARE_DESCRIPTIONS[itemType()] !== undefined
      ? 'Copy Share Link'
      : {
          content: (
            <div class="flex max-w-64 flex-col gap-0.5">
              <span>Copy Share Link</span>
              <span class="text-ink-muted">{SHARE_LINK_SUBTEXT}</span>
            </div>
          ),
        };

  const tooltip = () => {
    const share =
      shareStatus()?.tooltip ??
      (blockType() === 'agent'
        ? 'Share agent session'
        : blockType() === 'initiative'
          ? 'Share project'
          : inBlock
            ? 'This item has been shared with you.'
            : blockType() === 'project'
              ? 'Share folder'
              : `Share ${blockType()}`);
    if (requests.count() === 0) return share;
    return `${share} · ${pendingRequestsLabel(requests.count())}`;
  };

  return (
    <HeaderActionGroup label="Sharing" size={props.size}>
      <div
        ref={requests.ref}
        class="flex items-stretch touch:items-center touch:gap-1"
        onPointerEnter={warmShareDialog}
        onFocusIn={warmShareDialog}
      >
        <HeaderActionButton
          grouped
          size={isTouchDevice() ? undefined : props.size}
          label="Share"
          disabled={props.disabled}
          tooltip={tooltip()}
          count={requests.count()}
          countLabel={pendingRequestsLabel(requests.count())}
          icon={<IconShared class="size-4" />}
          onClick={() => {
            if (props.disabled) return;
            if (!isAuthenticated()) {
              openLoginModal();
            } else {
              analytics.track('share_menu_open', { blockType: blockType() });
              requests.open();
            }
          }}
        />

        <Show when={props.showCopyLink !== false}>
          <CopyButton
            as={ButtonGroup.Button}
            variant="ghost"
            aria-label="Copy Share Link"
            disabled={props.disabled}
            tooltip={copyLinkTooltip()}
            size={iconSize()}
            onClick={ShareLinkAction().action}
            icon={
              <Dynamic component={ShareLinkAction().icon} class="size-3.5" />
            }
          />
        </Show>
      </div>
    </HeaderActionGroup>
  );
}

const PERMISSION_ICONS = {
  comment: IconComment,
  view: IconEye,
  edit: IconEdit,
} as const;

export function ShareOptions(props: {
  editPermissionEnabled?: boolean;
  setPermissions: (accessLevel: AccessLevel | null) => void;
  permissions?: AccessLevel | null;
  hideNoAccess?: boolean;
  label?: string | '';
  disabled?: boolean;
  noBorder?: boolean;
  /** Grants this recipient can hold; removal stays governed by `hideNoAccess`. */
  allowedAccessLevels?: readonly AccessLevel[];
}) {
  const blockEditPermissionEnabled = isInBlock()
    ? blockEditPermissionEnabledSignal
    : () => true;
  const editPermissionEnabled = () =>
    props.editPermissionEnabled ?? blockEditPermissionEnabled();
  const blockName = isInBlock() ? useBlockName() : undefined;

  const options = createMemo(() => {
    const optionsList: { value: string; label: string }[] = [];

    // Always add view option
    optionsList.push({
      value: 'view',
      label: `Can ${accessLevelText('view').toLowerCase()}`,
    });

    // Add comment option if applicable
    if (blockName !== 'md' || ENABLE_MARKDOWN_COMMENTS) {
      optionsList.push({
        value: 'comment',
        label: `Can ${accessLevelText('comment').toLowerCase()}`,
      });
    }

    // Add edit option if enabled
    if (editPermissionEnabled()) {
      optionsList.push({
        value: 'edit',
        label: `Can ${accessLevelText('edit').toLowerCase()}`,
      });
    }

    // Add no access option if not hidden
    if (!props.hideNoAccess) {
      optionsList.push({ value: 'none', label: accessLevelText(null) });
    }

    const allowed = props.allowedAccessLevels;
    return allowed
      ? optionsList.filter(
          (option) =>
            option.value === 'none' ||
            allowed.includes(option.value as AccessLevel)
        )
      : optionsList;
  });

  const currentValue = createMemo(() => {
    if (props.permissions === null) return 'none';
    return props.permissions || 'none';
  });

  const currentValueText = createMemo(() => {
    const value = currentValue();
    if (value === 'none') return accessLevelText(null);
    return (
      options().find((option) => option.value === value)?.label ??
      accessLevelText(value as AccessLevel)
    );
  });

  const CurrentIcon = createMemo(() => {
    const value = currentValue();
    if (value === 'none') return IconX;
    return PERMISSION_ICONS[value as keyof typeof PERMISSION_ICONS];
  });

  const [isOpen, setIsOpen] = createSignal(false);

  const handleChange = (value: string) => {
    setIsOpen(false);
    if (value === 'none') {
      props.setPermissions(null);
    } else {
      props.setPermissions(value as AccessLevel);
    }
  };

  return (
    <Dropdown modal={false} open={isOpen()} onOpenChange={setIsOpen}>
      <Dropdown.Trigger
        variant="secondary"
        disabled={props.disabled}
        class={`min-w-16.75 py-1 pl-2 pr-1 flex items-center gap-1 ${props.noBorder ? 'border-0 sm:border' : ''}`}
        on:keydown={(e: KeyboardEvent) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.stopPropagation();
            e.preventDefault();
            setIsOpen((prev) => !prev);
          }
        }}
      >
        <Dynamic component={CurrentIcon()} class="size-4 shrink-0" />
        {currentValueText()}
        <ChevronDownIcon class="size-4 text-ink-extra-muted" />
      </Dropdown.Trigger>
      <Dropdown.Content portalScope="local">
        <Dropdown.RadioGroup value={currentValue()} onChange={handleChange}>
          <Dropdown.Group>
            <For each={options().filter((o) => o.value !== 'none')}>
              {(option) => {
                const Icon =
                  PERMISSION_ICONS[
                    option.value as keyof typeof PERMISSION_ICONS
                  ];
                return (
                  <Dropdown.RadioItem value={option.value}>
                    <div class="size-4 shrink-0">
                      {Icon && <Icon class="size-full" />}
                    </div>
                    <span class="flex-1 truncate">{option.label}</span>
                    <Dropdown.ItemIndicator>
                      <CheckIcon class="size-3.5 text-accent" />
                    </Dropdown.ItemIndicator>
                  </Dropdown.RadioItem>
                );
              }}
            </For>
          </Dropdown.Group>
          <Show when={!props.hideNoAccess}>
            <Dropdown.Group>
              <Dropdown.RadioItem value="none">
                <div class="size-4 shrink-0">
                  <IconX class="size-full" />
                </div>
                <span class="flex-1 truncate">{accessLevelText(null)}</span>
                <Dropdown.ItemIndicator>
                  <CheckIcon class="size-3.5 text-accent" />
                </Dropdown.ItemIndicator>
              </Dropdown.RadioItem>
            </Dropdown.Group>
          </Show>
        </Dropdown.RadioGroup>
      </Dropdown.Content>
    </Dropdown>
  );
}
