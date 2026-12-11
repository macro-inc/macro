import { agentInitial } from '@core/user/agent-initial';
import { proxyImageUrl } from '@core/util/imageProxy';
import { Avatar } from '@ui';
import { cn } from '@ui/utils/classname';
import { createSignal, Match, Switch } from 'solid-js';
import { bundledAppIcon } from './app-icons';

/**
 * A connector's picture: its catalog or server icon, else a bundled logo,
 * else a monogram tile of its name, so no row is ever blank. The icon comes
 * as data on the catalog entry or connection; it loads through the image
 * proxy to satisfy the app's COEP policy.
 */
export function ConnectorIcon(props: {
  appSlug: string;
  iconUrl?: string | null;
  /** What the monogram spells; the slug, title-cased, when absent. */
  name?: string;
  /** Sizing for the image, the bundled SVG and the monogram. */
  class?: string;
}) {
  const [failedUrl, setFailedUrl] = createSignal<string>();
  const iconUrl = () =>
    props.iconUrl && props.iconUrl !== failedUrl() ? props.iconUrl : undefined;
  const BundledIcon = () => bundledAppIcon(props.appSlug);
  const sizeClass = () => props.class ?? 'size-5';
  return (
    <Switch
      fallback={
        <ConnectorMonogram
          name={props.name ?? nameFromSlug(props.appSlug)}
          class={sizeClass()}
        />
      }
    >
      <Match when={iconUrl()} keyed>
        {(url) => (
          <RemoteIcon
            url={url}
            appSlug={props.appSlug}
            class={sizeClass()}
            onError={() => setFailedUrl(url)}
          />
        )}
      </Match>
      <Match when={BundledIcon()}>
        {(Icon) => {
          const C = Icon();
          return <C class={sizeClass()} />;
        }}
      </Match>
    </Switch>
  );
}

function RemoteIcon(props: {
  url: string;
  appSlug: string;
  class: string;
  onError: () => void;
}) {
  const [loaded, setLoaded] = createSignal(false);
  return (
    <img
      src={proxyImageUrl(props.url)}
      alt=""
      loading="lazy"
      onLoad={() => setLoaded(true)}
      onError={() => props.onError()}
      class={cn(props.class, 'shrink-0 rounded object-contain')}
      classList={{
        // Nothing, not a broken-image glyph, until it arrives.
        invisible: !loaded(),
        // The directory's Notion logo is black on transparent.
        'invert light-mode:invert-0': props.appSlug === 'notion',
      }}
    />
  );
}

/**
 * A tile with the first letter of `name`, in the avatar fallback's style:
 * what a connector with no icon, or one that failed to load, shows.
 */
export function ConnectorMonogram(props: { name: string; class?: string }) {
  return (
    <span
      class={cn('inline-flex shrink-0', props.class ?? 'size-5')}
      data-connector-monogram
      aria-hidden="true"
    >
      <Avatar size="fill" shape="square">
        <Avatar.Fallback class="font-semibold">
          {agentInitial(props.name)}
        </Avatar.Fallback>
      </Avatar>
    </span>
  );
}

/** `google_calendar` or `notion-mcp` as `Google Calendar`, `Notion Mcp`. */
export function nameFromSlug(slug: string): string {
  return slug
    .split(/[_-]/)
    .filter(Boolean)
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(' ');
}
