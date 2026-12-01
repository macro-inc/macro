import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { outputPreview } from '../core/run-summary';
import { outputValueText } from './run-text';

/** A step's output as JSON, indented. */
function outputJson(output: unknown): string {
  return JSON.stringify(output, null, 2) ?? 'null';
}

/** What a code step returned: its fields as a list, with the JSON a click away. */
export function StepOutput(props: { output: unknown }) {
  const [raw, setRaw] = createSignal(false);
  const preview = () => outputPreview(props.output);
  const single = () => {
    const shown = preview();
    return shown.kind === 'value' ? shown.value : undefined;
  };
  const fields = () => {
    const shown = preview();
    return shown.kind === 'fields' ? shown : undefined;
  };
  return (
    <section
      aria-label={t('routineRuns.returned')}
      class="grid min-w-0 gap-1.5"
    >
      <div class="flex items-center gap-2">
        <h4 class="text-xs font-medium text-ink-muted">
          {t('routineRuns.returned')}
        </h4>
        <Button
          variant="ghost"
          size="xs"
          aria-expanded={raw()}
          onClick={() => setRaw((shown) => !shown)}
        >
          {raw() ? t('routineRuns.hideJson') : t('routineRuns.showJson')}
        </Button>
      </div>
      <Switch>
        <Match when={raw()}>
          <pre class="max-h-64 min-w-0 select-text overflow-auto rounded-lg bg-control px-3 py-2 font-mono text-xs leading-relaxed text-ink">
            <code>{outputJson(props.output)}</code>
          </pre>
        </Match>
        <Match when={single()}>
          {(value) => (
            <p class="min-w-0 select-text break-words text-sm text-ink">
              {outputValueText(value())}
            </p>
          )}
        </Match>
        <Match when={fields()}>
          {(fields) => (
            <dl class="grid min-w-0 grid-cols-[minmax(0,10rem)_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">
              <For each={fields().fields}>
                {(field) => (
                  <div class="contents">
                    <dt class="truncate text-ink-muted">{field.label}</dt>
                    <dd class="min-w-0 select-text break-words text-ink">
                      {outputValueText(field.value)}
                    </dd>
                  </div>
                )}
              </For>
              <Show when={fields().more}>
                {(more) => (
                  <dd class="col-start-2 text-xs text-ink-muted">
                    {t('routineRuns.moreFields', { count: more() })}
                  </dd>
                )}
              </Show>
            </dl>
          )}
        </Match>
      </Switch>
    </section>
  );
}
