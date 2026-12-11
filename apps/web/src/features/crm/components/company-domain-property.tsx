import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import GlobeIcon from '@icon/system/regular/globe.svg';
import {
  type CompanyDomainChange,
  companyDomainOf,
  companyDomainProblem,
  companyDomainTyped,
  companyWebsiteUrl,
  MAX_COMPANY_DOMAIN_LENGTH,
} from '../core/company';
import { RecordValueList, RecordValuePill } from './contact-email-property';
import { RecordValueEditor } from './record-value-editor';
import { RecordValueRow } from './record-value-row';
import type { ValueChange } from './value-change';

type CompanyDomainProps = {
  domains: string[];
  change(domain: string, change: CompanyDomainChange): Promise<void>;
  errorMessage(error: unknown, change: CompanyDomainChange): string;
  /** Resolves to whether it copied; a failure reports itself. */
  copyLink(url: string): Promise<boolean>;
};

/**
 * One domain, the first being the primary. Any domain offers Remove: the
 * server refuses the one the company is named after, and the refusal shows
 * beside the rows. Every domain opens and copies its website.
 */
function CompanyDomainRow(props: {
  domain: string;
  busy: boolean;
  size: 'details' | 'editor';
  onOpen?: (anchor: HTMLButtonElement) => void;
  domainRef?: (element: HTMLButtonElement) => void;
  expanded?: boolean;
  onRemove(): void;
  copyLink(url: string): Promise<boolean>;
}) {
  const url = () => companyWebsiteUrl(props.domain);
  return (
    <RecordValueRow
      value={props.domain}
      icon={GlobeIcon}
      manageable
      busy={props.busy}
      size={props.size}
      openLabel={t('crm.manageCompanyDomain', { domain: props.domain })}
      onOpen={props.onOpen}
      valueRef={props.domainRef}
      expanded={props.expanded}
      remove={{
        label: t('crm.removeCompanyDomainNamed', { domain: props.domain }),
        tooltip: t('crm.companyDomainRemoveHelp'),
        run: () => props.onRemove(),
      }}
      website={{
        url: url(),
        open: {
          label: t('crm.openCompanyWebsite', { domain: props.domain }),
          tooltip: t('crm.openWebsite'),
        },
        copy: {
          label: t('crm.copyCompanyWebsiteLink', { domain: props.domain }),
          tooltip: t('crm.copyLink'),
          run: () => props.copyLink(url()),
        },
      }}
    />
  );
}

/** Every domain with Remove, under a field that adds another. */
function CompanyDomainEditor(props: {
  domains: string[];
  /** Owned by the editor's host, which keeps it open while a change saves. */
  request: ValueChange<CompanyDomainChange>;
  onClose(): void;
  copyLink(url: string): Promise<boolean>;
}) {
  const remove = async (domain: string, refocus: () => void) => {
    if (await props.request.run(domain, 'remove')) refocus();
  };

  return (
    <RecordValueEditor
      values={props.domains}
      canAdd
      field={{
        label: t('crm.domain'),
        formLabel: t('crm.addDomain'),
        placeholder: t('crm.companyDomainPlaceholder'),
        type: 'text',
        inputMode: 'url',
        help: t('crm.companyDomainAddHelp'),
        maxLength: MAX_COMPANY_DOMAIN_LENGTH,
        normalize: companyDomainOf,
        typed: companyDomainTyped,
        problem: (draft) => {
          const problem = companyDomainProblem(draft);
          return problem
            ? {
                message: t('crm.companyDomainEnter'),
                now: problem === 'invalid',
              }
            : undefined;
        },
      }}
      listLabel={t('crm.domains')}
      saving={props.request.saving()}
      error={props.request.error()}
      clearError={props.request.clearError}
      add={(domain) => props.request.run(domain, 'add')}
      onClose={props.onClose}
      row={(domain, refocus) => (
        <CompanyDomainRow
          size="editor"
          domain={domain}
          busy={props.request.saving()}
          onRemove={() => fireAndForget(remove(domain, refocus), 'crm')}
          copyLink={props.copyLink}
        />
      )}
    />
  );
}

/** The company header's domains: the primary, +N and the domain editor. */
export function CompanyDomainPill(props: CompanyDomainProps) {
  return (
    <RecordValuePill
      values={props.domains}
      primary={undefined}
      editable
      icon={GlobeIcon}
      emptyLabel={t('crm.domain')}
      listTitle={t('crm.domains')}
      label={(primary, others) => {
        if (props.domains.length === 0) return t('crm.addDomain');
        if (others === 0)
          return t('crm.companyDomainLabel', { domain: primary });
        return t('crm.companyDomainSummary', {
          domain: primary,
          count: others,
        });
      }}
      editorTitle={t('crm.domains')}
      change={props.change}
      errorMessage={props.errorMessage}
      editor={(request, close) => (
        <CompanyDomainEditor
          domains={props.domains}
          request={request}
          onClose={close}
          copyLink={props.copyLink}
        />
      )}
    />
  );
}

/**
 * Record details' Website: one line per domain, then the side panel's add
 * pill. Remove moves focus to Add domain.
 */
export function CompanyDomainList(props: CompanyDomainProps) {
  return (
    <RecordValueList
      values={props.domains}
      canAdd
      label={t('crm.domains')}
      addLabel={t('crm.addDomain')}
      editorTitle={t('crm.domains')}
      change={props.change}
      errorMessage={props.errorMessage}
      editor={(request, close) => (
        <CompanyDomainEditor
          domains={props.domains}
          request={request}
          onClose={close}
          copyLink={props.copyLink}
        />
      )}
      row={(domain, row) => (
        <CompanyDomainRow
          size="details"
          domain={domain}
          busy={row.busy}
          onOpen={row.open}
          domainRef={row.ref}
          expanded={row.expanded}
          onRemove={() => row.run('remove')}
          copyLink={props.copyLink}
        />
      )}
    />
  );
}
