import { getEntityNotifications } from '@app/features/soup/entity-notifications';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useIsAuthenticated } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { UnreadIndicator } from '@entity/components/UnreadIndicator';
import {
  createEffectOnEntityTypeNotification,
  notificationIsRead,
} from '@notifications/notification-helpers';
import { queryReadyGate } from '@queries/gate';
import type { SoupEntityRef } from '@queries/soup/graphql/entity-input';
import { useSoupItemsQuery } from '@queries/soup/items';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import { createMemo, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  favoriteEntityFields,
  favoriteUnreadSoupInput,
} from './favorite-unread-query';

/** Favorite rows share the entity's existing notification read state. */
export function FavoriteUnreadIndicator(props: { favorite: Favorite }) {
  const source = useGlobalNotificationSource();
  const authenticated = useIsAuthenticated();
  const fields = createMemo(() => favoriteEntityFields(props.favorite));
  const entityQuery = useSoupItemsQuery(
    () => favoriteUnreadSoupInput(props.favorite),
    () => ({
      enabled: authenticated() === true && fields() !== undefined,
      keepPreviousData: false,
      showSupportedForeignEntities: true,
      graphqlCacheFirstEntities: match(props.favorite.entityType)
        .returnType<SoupEntityRef[] | undefined>()
        .with('document', () => [
          { entityType: 'DOCUMENT', entityId: props.favorite.entityId },
        ])
        .with('project', () => [
          { entityType: 'PROJECT', entityId: props.favorite.entityId },
        ])
        .otherwise(() => undefined),
    })
  );
  createEffectOnEntityTypeNotification(
    source,
    props.favorite.entityType,
    (notification) => {
      if (
        entityQuery.isEnabled &&
        notification.entity_id === props.favorite.entityId
      ) {
        fireAndForget(entityQuery.refresh(), 'favorite-notifications');
      }
    }
  );
  const unread = () => {
    if (authenticated() !== true || !fields() || !queryReadyGate(entityQuery))
      return false;
    const entity = entityQuery.data.entities.find(
      (entity) => entity.id === props.favorite.entityId
    );
    return entity
      ? getEntityNotifications(entity, source).some(
          (notification) => !notificationIsRead(notification)
        )
      : false;
  };

  return (
    <Show when={unread()}>
      <UnreadIndicator active class="ml-auto" />
    </Show>
  );
}
