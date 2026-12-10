import { staticFileIdEndpoint } from '@core/constant/servers';
import { proxyImageUrl } from '@core/util/imageProxy';

type CompanyLogo = {
  customLogoFileId?: string | null;
  iconUrl?: string | null;
};

/**
 * Where a CRM company's icon loads from: its custom logo from static files,
 * else its website logo through the authenticated image proxy.
 */
export function companyLogoSrc(logo: CompanyLogo): string | undefined {
  if (logo.customLogoFileId) return staticFileIdEndpoint(logo.customLogoFileId);
  const url = logo.iconUrl;
  if (!url) return;
  if (!url.startsWith('https://') && !url.startsWith('http://')) return;
  return proxyImageUrl(url);
}
