import { openExternalUrl } from '@core/util/url';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import { cn } from '@ui';

/** A provider's help page, opened through the app's allow-listed opener. */
export function ExternalHelpLink(props: {
  url: string;
  label: string;
  /** Field help under a control, instead of a line of its own. */
  size?: 'sm' | 'xs';
}) {
  return (
    <a
      class={cn(
        'inline-flex items-center gap-1 justify-self-start self-start text-link not-touch:hover:text-link-hover not-touch:hover:underline',
        props.size === 'xs' ? 'text-xs' : 'text-sm'
      )}
      href={props.url}
      onClick={(event) => {
        event.preventDefault();
        openExternalUrl(props.url);
      }}
    >
      {props.label}
      <ArrowUpRightIcon class="size-3 shrink-0" aria-hidden="true" />
    </a>
  );
}
