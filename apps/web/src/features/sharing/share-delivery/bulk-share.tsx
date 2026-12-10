import { EntityActionSelection } from '@app/features/entity/bulk-edit/components/EntityActionSelection';
import { isShareableEntity } from '@app/features/sharing/global-share-modal/shareable-entity';
import { createConfiguredChannelMarkdownEditor } from '@channel/Input';
import { createMentionsTracker } from '@channel/Input/mentions-tracker';
import { authoredMentions } from '@channel/Input/message-payload';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import type { ItemMention } from '@core/component/LexicalMarkdown/plugins';
import { ShareRecipientField } from '@core/component/ShareRecipientField';
import { refetchDocumentShareButtonResource } from '@core/component/TopBar/ShareButton';
import { itemToBlockName } from '@core/constant/allBlocks';
import { useUserId } from '@core/context/user';
import { getDisplayName } from '@core/user';
import { tryMacroId } from '@core/user/macroId';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { OwnerLabel } from '@entity/owner/owner-display';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import { BulkAccess, ChannelRecipientLabel } from './components/bulk-access';
import type { Recipient } from './core/bulk-access';
import {
  type BulkAccess as BulkAccessState,
  createBulkAccess,
} from './primitives/create-bulk-access';
import {
  type AccessTarget,
  applyItemAccessChange,
  cancelItemAccessReads,
  reloadItemAccess,
  useChannelLabels,
  useItemAccess,
} from './queries/item-access';
import {
  type RecipientOption,
  toShareItem,
  useShareForm,
} from './share-delivery';
import { type BulkShareHandle, BulkShareView } from './views/bulk-share-view';

export type { BulkShareHandle } from './views/bulk-share-view';

export function BulkShare(props: {
  entities: EntityData[];
  onFinish: () => void;
  onCancel: () => void;
  ref?: (handle: BulkShareHandle) => void;
}) {
  const viewerId = useUserId();
  const shareable = createMemo(() => props.entities.filter(isShareableEntity));
  const items = createMemo(() =>
    shareable().map((entity) =>
      toShareItem({
        id: entity.id,
        kind: entity.type,
        name: entity.name,
        block: itemToBlockName(entity),
        canGrant: entity.ownerId === viewerId(),
      })
    )
  );
  const form = useShareForm(items, { location: 'bulk_share' });
  const accessTargets = createMemo(() =>
    shareable().map(
      (entity): AccessTarget => ({
        kind: entity.type,
        id: entity.id,
        name: entity.name,
        owned: entity.ownerId === viewerId(),
      })
    )
  );
  const access = useBulkAccess(accessTargets, viewerId);
  const channels = useChannelLabels(() =>
    access
      .summary()
      .recipients.flatMap(({ recipient }) =>
        recipient.t === 'channel' ? [recipient.id] : []
      )
  );
  // A channel is removed by name: one whose name is loading or couldn't be
  // read has none, so its row can't be told apart from another and Restrict
  // or the item's own dialog removes it instead.
  const accessRecipientName = (recipient: Recipient): string | undefined =>
    match(recipient)
      .with({ t: 'channel' }, ({ id }) => channels().labels.get(id)?.name)
      .with(
        { t: 'person' },
        ({ id }) => getDisplayName(tryMacroId(id)) || 'Unknown person'
      )
      .exhaustive();
  const channelsNaming = () =>
    !channels().settled &&
    access
      .summary()
      .recipients.some(({ recipient }) => recipient.t === 'channel');
  const channelLabel = (id: string): string | undefined => {
    const { labels, settled } = channels();
    return labels.get(id)?.name ?? (settled ? 'Conversation' : undefined);
  };
  const accessRecipientLabel = (recipient: Recipient) =>
    match(recipient)
      .with({ t: 'channel' }, ({ id }) => (
        <ChannelRecipientLabel
          name={channelLabel(id)}
          direct={channels().labels.get(id)?.direct ?? false}
        />
      ))
      .with({ t: 'person' }, ({ id }) => (
        <OwnerLabel ownerId={id} suppressClick showTooltip={false} />
      ))
      .exhaustive();
  const mentions = createMentionsTracker();
  const trackMentions =
    (change: (mention: ItemMention) => void) => (mention: ItemMention) => {
      change(mention);
      form.setMentions(authoredMentions(mentions.mentions()));
    };
  const editor = createConfiguredChannelMarkdownEditor({
    namespace: 'bulk-share-markdown',
    resolveAppLink: useMacroMentionLinkResolver(),
    enableMentions: true,
    onChange: form.setText,
    onMentionCreate: trackMentions(mentions.onMentionCreate),
    onMentionRemove: trackMentions(mentions.onMentionRemove),
  });

  return (
    <BulkShareView
      form={form}
      count={items().length}
      selection={<EntityActionSelection entities={props.entities} />}
      recipientField={<ShareRecipientField form={form} />}
      messageField={
        <MarkdownShell
          config={editor}
          placeholder="Optional message"
          portalScope="local"
          class="text-sm"
          disabled={form.locked()}
        />
      }
      focusMessage={() => editor.controls.focus()}
      recipientName={recipientName}
      onSubmitted={refetchDocumentShareButtonResource}
      onFinish={props.onFinish}
      onCancel={props.onCancel}
      ref={props.ref}
      access={
        <BulkAccess
          summary={access.summary()}
          status={access.status()}
          locked={form.locked()}
          recipientLabel={accessRecipientLabel}
          recipientName={accessRecipientName}
          retrySweeps={access.retrySweeps()}
          namesLoading={channelsNaming()}
          onRun={(action) => fireAndForget(access.run(action), 'bulk-share')}
          onRetry={() => fireAndForget(access.retry(), 'bulk-share')}
        />
      }
      accessChanged={access.changed}
      accessApplying={() => access.status().t === 'applying'}
    />
  );
}

/** Who has each selected item, and the actions that take access away. */
function useBulkAccess(
  targets: Accessor<readonly AccessTarget[]>,
  viewerId: Accessor<string | undefined>
): BulkAccessState {
  return createBulkAccess(useItemAccess(targets, viewerId), {
    apply: applyItemAccessChange,
    // The active span does not survive an `await`: each call that sends
    // requests runs inside it and starts them before its first `await`.
    refresh: async (items, span) => {
      await cancelItemAccessReads(items);
      await span.run(() => reloadItemAccess(items));
      // Open items' Share buttons keep their own copies. Their refresh reads
      // every item's share settings again, so it goes after the card's reads
      // settle rather than restarting them.
      span.run(() => refetchDocumentShareButtonResource());
    },
  });
}

function recipientName(recipient: RecipientOption): string {
  return match(recipient)
    .with({ kind: 'channel' }, ({ id, data }) => data.name ?? id)
    .with(
      { kind: 'user' },
      { kind: 'contact' },
      ({ data }) => data.name || data.email
    )
    .with({ kind: 'custom' }, ({ data }) => data.email)
    .exhaustive();
}
