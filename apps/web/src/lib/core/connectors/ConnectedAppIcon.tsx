import { useConnectorCatalogAppsQuery } from '@queries/connectors';
import { queryReadyGate } from '@queries/gate';
import { ConnectorIcon } from './ConnectorIcon';

/**
 * Icon for a connected app, whose record knows its slug and not its logo.
 */
export function ConnectedAppIcon(props: { appSlug: string; class?: string }) {
  const apps = useConnectorCatalogAppsQuery();
  const iconUrl = () =>
    queryReadyGate(apps) ? apps.data.get(props.appSlug)?.iconUrl : undefined;
  return (
    <ConnectorIcon
      appSlug={props.appSlug}
      iconUrl={iconUrl()}
      class={props.class}
    />
  );
}
