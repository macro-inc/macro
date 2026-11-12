import { t } from '@app/lib/i18n';
import GlobeIcon from '@icon/system/regular/globe.svg';
import { Button, cn } from '@ui';

export function TranslationButton(props: {
  pending: boolean;
  translated: boolean;
  surface: 'channel' | 'email';
  onClick: (event: MouseEvent) => void;
}) {
  const label = () =>
    props.translated ? t('common.showOriginal') : t('common.translate');
  return (
    <Button
      size="icon-xs"
      variant={props.translated ? 'accent' : 'ghost'}
      finish="flat"
      aria-label={label()}
      tooltip={label()}
      aria-pressed={props.translated}
      loading={props.pending}
      class={cn(
        'align-middle shrink-0',
        props.surface === 'channel' && 'inline-flex ml-1',
        props.surface === 'email' && 'absolute top-0 right-0 z-1',
        props.surface === 'email' &&
          !props.translated &&
          !props.pending &&
          'not-touch:opacity-0 not-touch:group-hover/message:opacity-100 not-touch:focus-visible:opacity-100'
      )}
      onPointerDown={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        props.onClick(event);
      }}
    >
      <GlobeIcon class="size-4" aria-hidden="true" />
    </Button>
  );
}
