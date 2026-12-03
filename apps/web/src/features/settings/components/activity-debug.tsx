import { useFlow } from '@app/observability/flow';
import { Button, Input } from '@ui';
import {
  createResource,
  createSignal,
  createUniqueId,
  For,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { SettingsCard, SettingsSection } from '../primitives';
import {
  type InspectActivityRequest,
  inspectActivity,
} from '../queries/activity-debug';
import { SettingsSelect } from './settings-select';

const ENTITY_TYPES = [
  { id: 'crm_company', name: 'Company' },
  { id: 'crm_contact', name: 'Contact' },
  { id: 'crm_pipeline', name: 'Pipeline' },
  { id: 'task', name: 'Task' },
  { id: 'document', name: 'Document' },
];

/** Local-only inspection of authorized activity, without caching raw payloads. */
export function ActivityDebug() {
  const flow = useFlow();
  const inputId = createUniqueId();
  const [kind, setKind] = createSignal('crm_company');
  const [entityId, setEntityId] = createSignal('');
  const [request, setRequest] = createSignal<InspectActivityRequest>();
  let controller: AbortController | undefined;
  onCleanup(() => controller?.abort());

  const [page] = createResource(request, (input) =>
    flow.task('activity.inspect', (span) => {
      span.setAttr('entity.id', input.entityId);
      controller?.abort();
      controller = new AbortController();
      return inspectActivity(input, controller.signal).then((result) => ({
        request: input,
        result,
      }));
    })
  );

  return (
    <SettingsSection
      title="Activity inspector"
      description="Local development only. Payloads use your current permissions; private or inaccessible changes are omitted. Attribution is derived from actor and subject."
    >
      <SettingsCard>
        <form
          class="flex flex-col gap-3 p-4"
          onSubmit={(event) => {
            event.preventDefault();
            const id = entityId().trim();
            if (!id) return;
            setRequest({
              entityType: kind() === 'task' ? 'document' : kind(),
              entityId: id,
              limit: 25,
            });
          }}
        >
          <div class="flex flex-wrap items-end gap-3">
            <SettingsSelect
              label="Entity type"
              options={ENTITY_TYPES}
              value={kind()}
              onChange={setKind}
              class="min-w-40 flex-1"
            />
            <label
              for={inputId}
              class="flex min-w-48 flex-[2] flex-col gap-1 text-sm"
            >
              Entity ID
              <Input
                id={inputId}
                value={entityId()}
                onInput={(event) => setEntityId(event.currentTarget.value)}
                placeholder="Paste an entity ID"
              />
            </label>
            <Button
              type="submit"
              variant="secondary"
              disabled={!entityId().trim() || page.loading}
            >
              Inspect
            </Button>
          </div>
          <p class="text-xs text-ink-muted">
            No impersonation: sign in as another member to compare visibility.
          </p>
        </form>
        <Suspense
          fallback={
            <p class="px-4 pb-4 text-sm text-ink-muted">Loading activity…</p>
          }
        >
          <Show when={page()}>
            {(answer) =>
              answer().result.match(
                (data) => (
                  <div class="flex flex-col gap-3 border-t border-edge-muted p-4">
                    <p class="break-all text-xs text-ink-muted">
                      Viewing {answer().request.entityId}
                    </p>
                    <Show when={data.records.length === 0}>
                      <p class="text-sm text-ink-muted">
                        No visible rows in this page. Continue if another page
                        is available.
                      </p>
                    </Show>
                    <For each={data.records}>
                      {(record) => (
                        <details open class="min-w-0 text-sm">
                          <summary class="break-words text-ink">
                            {record.action} ·{' '}
                            {new Date(record.occurred_at).toLocaleString()}
                          </summary>
                          <pre class="mt-2 max-h-96 overflow-auto whitespace-pre-wrap break-all text-xs text-ink-muted">
                            {JSON.stringify(
                              {
                                ...record,
                                attribution:
                                  record.actor_id === record.subject_id
                                    ? 'direct'
                                    : 'delegated',
                              },
                              null,
                              2
                            )}
                          </pre>
                        </details>
                      )}
                    </For>
                    <Show when={data.nextCursor}>
                      {(cursor) => (
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={page.loading}
                          onClick={() => {
                            setRequest({
                              ...answer().request,
                              cursor: cursor(),
                            });
                          }}
                        >
                          Next page
                        </Button>
                      )}
                    </Show>
                  </div>
                ),
                (errors) => (
                  <p role="alert" class="px-4 pb-4 text-sm text-failure">
                    {errors.map((error) => error.message).join(' ')}
                  </p>
                )
              )
            }
          </Show>
        </Suspense>
      </SettingsCard>
    </SettingsSection>
  );
}
