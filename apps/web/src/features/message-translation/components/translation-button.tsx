import { t } from '@app/lib/i18n';
import TranslateIcon from '@icon/system/regular/translate.svg';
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
      data-message-translation
      loading={props.pending}
      class={cn('align-middle shrink-0', props.surface === 'email' && 'mr-0.5')}
      onPointerDown={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
      onClick={(event) => {
        event.stopPropagation();
        props.onClick(event);
      }}
    >
      <TranslateIcon
        class={props.surface === 'email' ? 'size-3.5' : 'size-4'}
        aria-hidden="true"
      />
    </Button>
  );
}
