import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { ShareStatusBadge } from '@core/component/TopBar/ShareStatusBadge';
import type { DateValue } from '@core/util/date';
import {
  type CrmCompanyEntity,
  formatDateAndTime,
  formatRelativeTimestamp,
} from '@entity';
import ClockIcon from '@icon/system/regular/clock.svg';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button, Dropdown, Tooltip } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createEffect, createSignal, onCleanup, onMount, Show } from 'solid-js';
import { AddToPipeline } from '../add-to-pipeline';
import { useCrmContext } from '../context/crm-context';
import { CompanyDomainField } from './company-domain-field';
import { CompanyVisibilityButton } from './company-visibility-button';
import { CompanyHeadingActions } from './record-actions';
import { useSetCompanyNameMutation } from './use-crm';

function Description(props: { text: string }) {
  const [expanded, setExpanded] = createSignal(false);
  const [hasOverflow, setHasOverflow] = createSignal(false);
  let ref: HTMLParagraphElement | undefined;

  // Measure overflow while clamped; rerun when the text changes, after
  // collapsing back, and when the width changes (the header mounts before
  // its layout settles). Skip while expanded — clientHeight then equals
  // scrollHeight and would flip hasOverflow off incorrectly.
  const measure = () => {
    if (ref && !expanded())
      setHasOverflow(ref.scrollHeight > ref.clientHeight + 1);
  };
  createEffect(() => {
    props.text;
    if (expanded()) return;
    requestAnimationFrame(measure);
  });
  onMount(() => createResizeObserver(() => ref, measure));

  return (
    <div class="flex flex-col items-start gap-0.5">
      <p
        ref={ref}
        class={`text-sm text-ink-muted ${expanded() ? '' : 'line-clamp-3'}`}
      >
        {props.text}
      </p>
      <Show when={hasOverflow()}>
        <button
          type="button"
          onClick={() => setExpanded(!expanded())}
          class="text-xs text-ink-muted underline hover:text-ink"
        >
          {expanded() ? 'Show less' : 'Show more'}
        </button>
      </Show>
    </div>
  );
}

// Renames write the team-scoped `custom_name` override, never the global
// directory.
function TitleEditor(props: { company: CrmCompanyEntity }) {
  const renameMutation = useSetCompanyNameMutation();
  return (
    <InlineTitleEditor
      value={props.company.name}
      placeholder="Company"
      ariaLabel="Company name"
      class="w-full text-2xl"
      onRename={(name) =>
        renameMutation.mutate({ companyId: props.company.id, name })
      }
    />
  );
}

function CompanyLogoEditor(props: { company: CrmCompanyEntity }) {
  const context = useCrmContext();
  const mutation = context.changeCompanyLogo();
  let alive = true;
  onCleanup(() => {
    alive = false;
  });
  const save = (file: File | null) => {
    if (mutation.isPending) return;
    mutation
      .mutateAsync({ companyId: props.company.id, file })
      .catch(() => context.feedback.failure(t('crmRecord.logoFailed')));
  };
  return (
    <Dropdown>
      <Dropdown.Trigger
        as={Button}
        variant="ghost"
        size="icon-md"
        aria-label={t('crmRecord.changeLogo')}
        tooltip={t('crmRecord.changeLogo')}
        disabled={mutation.isPending}
      >
        <EntityIcon
          targetType="crm_company"
          iconUrl={props.company.iconUrl}
          customLogoFileId={props.company.customLogoFileId}
          size="fill"
        />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-56 max-w-[calc(100vw-2rem)]">
        <Dropdown.Item
          onSelect={() => {
            const id = props.company.id;
            context.chooseCompanyLogo((file) => {
              if (alive && props.company.id === id) save(file);
            });
          }}
        >
          {props.company.customLogoFileId
            ? t('crmRecord.replaceLogo')
            : t('crmRecord.uploadLogo')}
        </Dropdown.Item>
        <Show when={props.company.customLogoFileId}>
          <Dropdown.Item onSelect={() => save(null)}>
            {t('crmRecord.resetLogo')}
          </Dropdown.Item>
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );
}

/** When the team last emailed with the company, from synced workspace mail. */
function LastInteracted(props: { at: DateValue }) {
  return (
    <Tooltip label={formatDateAndTime(props.at)}>
      <span class="inline-flex items-center gap-1 self-start text-xs text-ink-muted">
        <ClockIcon class="size-3" />
        Last interacted {formatRelativeTimestamp(props.at)}
      </span>
    </Tooltip>
  );
}

/**
 * Company overview header laid out like a project: the name, with Restore
 * once archived; its domains beside Email, Task, Add to pipeline and Archive,
 * which wrap together and take their own line on phones; its pre-generated
 * description; then when the team last heard from it. Rows sit an even 16px
 * apart.
 */
export function CompanyHeader(props: { company?: CrmCompanyEntity }) {
  const context = useCrmContext();
  return (
    <div class="flex flex-col gap-4">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <Show
          when={props.company}
          fallback={
            <div class="size-8 shrink-0">
              <EntityIcon targetType="crm_company" size="fill" />
            </div>
          }
        >
          {(company) => <CompanyLogoEditor company={company()} />}
        </Show>
        <h1 class="min-w-0 max-w-full mobile:flex-1 text-2xl font-semibold">
          <Show
            when={props.company}
            fallback={
              <Skeleton.Root label="Loading company">
                <Skeleton.Line size="title" width={192} />
              </Skeleton.Root>
            }
          >
            {(company) => <TitleEditor company={company()} />}
          </Show>
        </h1>
        <Show when={props.company}>
          <ShareStatusBadge
            label={t('crmRecord.teamVisibility')}
            tooltip={t(
              props.company?.hidden
                ? 'crmRecord.sharedWithAdmins'
                : 'crmRecord.sharedWithTeam'
            )}
          />
        </Show>
        <Show when={props.company}>
          {(company) => (
            <CompanyVisibilityButton identity companyId={company().id} />
          )}
        </Show>
      </div>
      <Show
        when={props.company}
        fallback={
          <Skeleton.Root label="Loading company details" class="flex gap-2">
            <Skeleton.Box radius="full" class="h-7 w-32" />
            <Skeleton.Box radius="full" class="h-7 w-24" />
            <Skeleton.Box radius="full" class="h-7 w-28" />
          </Skeleton.Root>
        }
      >
        {(company) => (
          <div
            class="flex flex-wrap items-center gap-2"
            aria-label="Company details"
          >
            <Show when={company().id} keyed>
              {(_id) => (
                <CompanyDomainField company={company()} surface="header" />
              )}
            </Show>
            <div class="flex shrink-0 items-center gap-2 mobile:w-full">
              <CompanyHeadingActions company={company()} />
              <AddToPipeline
                record={{
                  type: 'company',
                  id: company().id,
                  name: company().name,
                  detail: company().domains[0]?.domain ?? '',
                }}
              />
              <CompanyVisibilityButton companyId={company().id} />
            </div>
          </div>
        )}
      </Show>
      <Show
        when={props.company?.emailBlocked || props.company?.emailSync === false}
      >
        <Button
          variant="link"
          size="sm"
          class="self-start"
          onClick={() => context.openBlockedDomains()}
        >
          {t('crmRecord.emailBlocked')}
        </Button>
      </Show>
      <Show when={props.company?.description}>
        {(description) => <Description text={description()} />}
      </Show>
      {/* `updatedAt` carries `crm_companies.last_interaction`, which the
          backend keeps fresh from synced workspace emails. */}
      <Show when={props.company?.updatedAt}>
        {(lastInteraction) => <LastInteracted at={lastInteraction()} />}
      </Show>
    </div>
  );
}
