import { t } from '@app/lib/i18n';

export function ArtifactNotice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

export function ArtifactLoading() {
  return <ArtifactNotice text={t('artifacts.loading')} />;
}
