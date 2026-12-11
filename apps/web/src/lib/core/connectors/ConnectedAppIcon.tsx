import { useConnectorCatalogAppsQuery } from '@queries/connectors';
import { queryReadyGate } from '@queries/gate';
import { ConnectorIcon } from './ConnectorIcon';
import { integrationId } from './integration-id';

/**
 * Icon for a connected app, whose record knows its slug and not its logo.
 */
export function ConnectedAppIcon(props: { appSlug: string; class?: string }) {
  const apps = useConnectorCatalogAppsQuery();
  // An old pin may name a product: show its integration's logo.
  const appSlug = () => integrationId(props.appSlug);
  const iconUrl = () =>
    queryReadyGate(apps) ? apps.data.get(appSlug())?.iconUrl : undefined;
  return (
    <ConnectorIcon
      appSlug={appSlug()}
      iconUrl={iconUrl()}
      class={props.class}
    />
  );
}
