import { dssFetch } from './client';
import type { ApplyRequest } from './generated/schemas/applyRequest';
import type { ApplyResponse } from './generated/schemas/applyResponse';
import type { CreateProjectTemplateRequest } from './generated/schemas/createProjectTemplateRequest';
import type { ProjectTemplate } from './generated/schemas/projectTemplate';
import type { ProjectTemplateConfiguration } from './generated/schemas/projectTemplateConfiguration';
import type { UpdateProjectTemplateRequest } from './generated/schemas/updateProjectTemplateRequest';

export function listProjectTemplates(
  teamId?: string,
  signal?: AbortSignal,
  after?: string
) {
  const params = new URLSearchParams();
  if (teamId) params.set('teamId', teamId);
  if (after) params.set('after', after);
  const query = params.size ? `?${params}` : '';
  return dssFetch<ProjectTemplate[]>(`/project_templates${query}`, { signal });
}

export function getProjectTemplate(id: string) {
  return dssFetch<ProjectTemplate>(
    `/project_templates/${encodeURIComponent(id)}`
  );
}

export function createProjectTemplate(body: CreateProjectTemplateRequest) {
  return dssFetch<ProjectTemplate>('/project_templates', {
    method: 'POST',
    body: JSON.stringify(body),
    trace: { expectedStatusCodes: [409] },
  });
}

export function updateProjectTemplate(
  id: string,
  body: UpdateProjectTemplateRequest
) {
  return dssFetch<ProjectTemplate>(
    `/project_templates/${encodeURIComponent(id)}`,
    {
      method: 'PUT',
      body: JSON.stringify(body),
      trace: { expectedStatusCodes: [409] },
    }
  );
}

export function deleteProjectTemplate(id: string, revision: number) {
  return dssFetch(
    `/project_templates/${encodeURIComponent(id)}?${new URLSearchParams({ revision: String(revision) })}`,
    {
      method: 'DELETE',
      trace: { expectedStatusCodes: [409] },
    }
  );
}

export function captureProjectTemplate(id: string, timeZone: string) {
  return dssFetch<ProjectTemplateConfiguration>(
    `/project_templates/capture/${encodeURIComponent(id)}`,
    {
      method: 'POST',
      body: JSON.stringify({ timeZone }),
    }
  );
}

export function applyProjectTemplate(body: ApplyRequest) {
  return dssFetch<ApplyResponse>('/project_templates/apply', {
    method: 'POST',
    body: JSON.stringify(body),
    trace: { expectedStatusCodes: [409] },
  });
}
