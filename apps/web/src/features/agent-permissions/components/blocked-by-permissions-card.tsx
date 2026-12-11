import { t } from '@app/lib/i18n';
import ProhibitIcon from '@icon/system/regular/prohibit.svg';
import { Button, Card, Item } from '@ui';
import { Show } from 'solid-js';
import type { ResolvedMethod } from '../core/model';
import { RichText } from './rich-text';
import { blockedBody } from './wording';

/**
 * A program the agent's permissions refused before it ran, because SDK
 * methods it calls are set to Deny: one sentence summing up what it couldn't
 * do, and the way to change it. The denied methods aren't listed one by one.
 */
export function BlockedByPermissionsCard(props: {
  agent: string;
  methods: readonly ResolvedMethod[];
  /** Absent when the viewer can't reach the agent's settings. */
  onEditPermissions?: () => void;
}) {
  return (
    <Card
      variant="filled"
      depth={3}
      role="region"
      aria-label={t('agentPermissionsChat.blockedTitle')}
      class="overflow-hidden text-ink"
      data-permission-blocked
    >
      <Card.Header class="pb-2">
        <Item class="items-start gap-3 border-0 p-0">
          <Item.Media class="text-failure">
            <ProhibitIcon />
          </Item.Media>
          <Item.Content class="min-w-0 gap-1">
            <Card.Title>{t('agentPermissionsChat.blockedTitle')}</Card.Title>
            <Card.Description class="leading-5 [overflow-wrap:anywhere]">
              <RichText segments={blockedBody(props.agent, props.methods)} />
            </Card.Description>
          </Item.Content>
        </Item>
      </Card.Header>
      <Show when={props.onEditPermissions}>
        {(onEdit) => (
          <Card.Footer class="justify-end border-0 pt-0">
            <Button
              type="button"
              size="md"
              variant="secondary"
              onClick={() => onEdit()()}
            >
              {t('agentPermissionsChat.editPermissions')}
            </Button>
          </Card.Footer>
        )}
      </Show>
    </Card>
  );
}
