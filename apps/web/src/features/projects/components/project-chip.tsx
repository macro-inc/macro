import { t } from '@app/lib/i18n';
import ProjectIcon from '@icon/system/regular/cube.svg';
import { TruncatedText } from '@ui';
import { Show } from 'solid-js';
import { AppearanceGlyph } from '../../entity-appearance/components/appearance-glyph';
import { appearanceColor } from '../../entity-appearance/core/appearance';
import type { TaskProjectReference } from '../core/project';

export function ProjectChip(props: {
  reference?: TaskProjectReference;
  onOpen(id: string, event: MouseEvent): void;
}) {
  const visible = () =>
    props.reference?.state === 'visible' ? props.reference : undefined;
  return (
    <Show
      when={visible()}
      fallback={
        <span class="text-ink-extra-muted">
          {props.reference?.state === 'unavailable'
            ? t('tasksView.unavailableProject')
            : '—'}
        </span>
      }
    >
      {(project) => (
        <button
          type="button"
          data-blocks-navigation
          class="inline-flex max-w-full items-center gap-1 rounded-sm border border-edge-muted px-1.5 py-0.5 text-xs hover:bg-hover"
          onClick={(event) => {
            event.stopPropagation();
            props.onOpen(project().id, event);
          }}
        >
          <span
            class="size-3 shrink-0"
            style={{
              color: appearanceColor(project().appearance?.color),
              'container-type': 'inline-size',
            }}
          >
            <AppearanceGlyph appearance={project().appearance}>
              <ProjectIcon class="size-full" />
            </AppearanceGlyph>
          </span>
          <TruncatedText text={project().name} />
        </button>
      )}
    </Show>
  );
}
