import { openExternalUrl } from '@core/util/url';

/** A provider's help page, opened through the app's allow-listed opener. */
export function ExternalHelpLink(props: { url: string; label: string }) {
  return (
    <a
      class="self-start text-sm text-accent not-touch:hover:underline"
      href={props.url}
      onClick={(event) => {
        event.preventDefault();
        openExternalUrl(props.url);
      }}
    >
      {props.label}
    </a>
  );
}
