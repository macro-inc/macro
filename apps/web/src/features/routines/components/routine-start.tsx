import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { createSignal, createUniqueId, For, type JSX, Show } from 'solid-js';
import type { RoutineTemplate } from '../core/routine-templates';
import { CompactRoutineCard } from './compact-routine-card';

const TEMPLATE_PREVIEW_COUNT = 4;

/**
 * Where a new routine starts: describe it for AI to draft, or pick a
 * template. Either opens the new routine's page to review before it's saved.
 */
export function RoutineStart(props: {
  /** The description box; absent where AI drafting is unavailable. */
  describe?: JSX.Element;
  templates: RoutineTemplate[];
  onTemplate(template: RoutineTemplate): void;
  onBrowseDiscover?: () => void;
}) {
  const headingId = createUniqueId();
  const gridId = createUniqueId();
  const [expanded, setExpanded] = createSignal(false);
  return (
    <div class="grid min-w-0 gap-5 pb-4">
      {props.describe}
      <Show when={props.templates.length}>
        <section aria-labelledby={headingId} class="grid min-w-0 gap-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <h2 id={headingId} class="text-sm font-semibold text-ink">
              {t('routineSuggestions.templates')}
            </h2>
            <Show
              when={props.onBrowseDiscover}
              fallback={
                <Show when={props.templates.length > TEMPLATE_PREVIEW_COUNT}>
                  <Button
                    variant="ghost"
                    size="sm"
                    aria-expanded={expanded()}
                    aria-controls={gridId}
                    onClick={() => setExpanded((current) => !current)}
                  >
                    {expanded()
                      ? t('routineSuggestions.showFewerTemplates')
                      : t('routineSuggestions.showAllTemplates')}
                  </Button>
                </Show>
              }
            >
              {(browse) => (
                <Button variant="ghost" size="sm" onClick={() => browse()()}>
                  {t('routinesList.browseDiscover')}
                </Button>
              )}
            </Show>
          </div>
          <ul
            id={gridId}
            class="grid min-w-0 grid-cols-[repeat(auto-fit,minmax(min(100%,17rem),1fr))] gap-2.5"
          >
            <For
              each={
                expanded()
                  ? props.templates
                  : props.templates.slice(0, TEMPLATE_PREVIEW_COUNT)
              }
            >
              {(template) => (
                <CompactRoutineCard
                  placement="dialog"
                  title={template.title}
                  surface={template.surfaces[0] ?? 'agents'}
                  summary={template.description}
                >
                  <Button
                    variant="secondary"
                    size="xs"
                    aria-label={t('routineSuggestions.useTemplateName', {
                      name: template.title,
                    })}
                    onClick={() => props.onTemplate(template)}
                  >
                    {t('routineSuggestions.useTemplate')}
                  </Button>
                </CompactRoutineCard>
              )}
            </For>
          </ul>
        </section>
      </Show>
    </div>
  );
}
