import {
  type FlagOn,
  importSourceFor,
} from '@app/features/connector-import/core/catalog';
import type {
  ImportCategoryConfig,
  ImportProvider,
} from '@app/features/connector-import/core/providers';
import { useImportFlags } from '@app/features/connector-import/primitives/import-flags';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { Telemetry } from '@macro-inc/observability';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { createSignal, Show, Suspense } from 'solid-js';
import { match } from 'ts-pattern';
import { ConnectAction } from '../integration-ui';

const loadDialog = () =>
  import('@app/features/connector-import/connector-import-dialog');
const ConnectorImportDialogHost = lazyNamed(
  loadDialog,
  'ConnectorImportDialogHost'
);

type ImportSource = { config: ImportCategoryConfig; provider: ImportProvider };

/**
 * Where Macro can import the app's data for this person: a row behind a
 * rollout flag waits for it, and a CRM import is withheld once their CRM
 * access is proven off.
 */
function availableImportSource(
  appSlug: string,
  flagOn: FlagOn
): ImportSource | undefined {
  const found = importSourceFor(appSlug, flagOn);
  if (found?.config.category === 'crm' && !crmAccessAllowed()) return;
  return found;
}

/**
 * Offers Macro's importer beside Connect for apps it can import from: the
 * importer copies the app's data into Macro, while Connect only gives agents
 * the app's tools.
 */
export function ImportAction(props: { appSlug: string; name: string }) {
  const flagOn = useImportFlags();
  const source = () => availableImportSource(props.appSlug, flagOn);

  // The importer's state lives under the offer: once the app stops being
  // offered it is discarded, so it never reopens without a click.
  return (
    <Show when={source()}>
      {(found) => (
        <OfferedImport
          appSlug={props.appSlug}
          name={props.name}
          source={found()}
        />
      )}
    </Show>
  );
}

function OfferedImport(props: {
  appSlug: string;
  name: string;
  source: ImportSource;
}) {
  const [open, setOpen] = createSignal(false);
  // The dialog's code loads on first open.
  const [opened, setOpened] = createSignal(false);
  const [opener, setOpener] = createSignal<HTMLElement>();

  return (
    <>
      <ConnectAction
        label="Import"
        variant="neutral"
        ariaLabel={`Import from ${props.name}`}
        onClick={() => {
          const active = document.activeElement;
          setOpener(active instanceof HTMLElement ? active : undefined);
          // Mount only once the dialog's code has loaded, so a failed
          // chunk load leaves Import available to retry.
          fireAndForget(
            Telemetry.span('connector_import.open', async (span) => {
              span.setAttr('connector.app_slug', props.appSlug);
              await loadDialog();
              setOpened(true);
              setOpen(true);
            }),
            'connections-settings'
          );
        }}
      />
      <Show when={opened()}>
        <Suspense fallback={null}>
          <ConnectorImportDialogHost
            config={{
              ...props.source.config,
              // The dialog names the provider as its row does: a connector
              // provider such as "Notion API" by its own name.
              providers: [{ ...props.source.provider, name: props.name }],
            }}
            open={open()}
            onOpenChange={setOpen}
            opener={opener()}
          />
        </Suspense>
      </Show>
    </>
  );
}

/** One line on what connecting an app does in Macro, not what the app is. */
export function connectorDescription(
  appSlug: string,
  name: string,
  flagOn: FlagOn
): string {
  const found = availableImportSource(appSlug, flagOn);
  if (!found) {
    return `Agents can use ${name} when you ask them to. Nothing is copied into Macro.`;
  }
  const destination = match(found.config.category)
    .with('files', () => 'your Drive')
    .with('tasks', () => 'Tasks')
    .with('crm', () => 'the CRM')
    .with('channels', () => 'Macro')
    .exhaustive();
  const items = found.provider.detail;
  return `Import ${items.charAt(0).toLowerCase()}${items.slice(1)} into ${destination}, or connect so agents can use ${name} without copying anything.`;
}
