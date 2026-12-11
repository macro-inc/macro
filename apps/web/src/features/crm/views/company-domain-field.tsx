import { Dynamic } from 'solid-js/web';
import {
  CompanyDomainList,
  CompanyDomainPill,
} from '../components/company-domain-property';
import { useCrmContext } from '../context/crm-context';
import { domainEditError } from './company-domain-error';

/**
 * The company's domains: one pill in the header, a line each in Record
 * details. Key it by the company's id so navigation cannot reuse an old draft.
 */
export function CompanyDomainField(props: {
  company: { id: string; domains: { domain: string }[] };
  surface: 'header' | 'details';
}) {
  const context = useCrmContext();
  const mutation = context.editCompanyDomain();
  return (
    <Dynamic
      component={
        props.surface === 'header' ? CompanyDomainPill : CompanyDomainList
      }
      domains={props.company.domains.map((domain) => domain.domain)}
      errorMessage={domainEditError}
      copyLink={context.copyWebsiteLink}
      change={async (domain, change) => {
        await mutation.mutateAsync({
          companyId: props.company.id,
          domain,
          change,
        });
      }}
    />
  );
}
