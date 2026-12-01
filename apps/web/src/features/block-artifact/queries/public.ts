/**
 * Public links: the visitor's view of a public page, the owner's View as
 * visitor, reports, and the team's switch and report queue, over the
 * document storage service's `/artifacts` routes.
 */

import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { ArtifactReportDecision } from '@service-storage/generated/schemas/artifactReportDecision';
import type { ArtifactVisitorViewResponse } from '@service-storage/generated/schemas/artifactVisitorViewResponse';
import { useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { artifactKeys } from './keys';

/** Who asks for the public page: a visitor, or its owner previewing it. */
export type VisitorViewMode = 'public' | 'preview';

/**
 * The public page's frame and a token that names nobody, always for the
 * current version. Never cached: each token lasts minutes.
 */
export async function fetchVisitorView(
  mode: VisitorViewMode,
  documentId: string
): Promise<ArtifactVisitorViewResponse> {
  return await throwOnErr(() =>
    mode === 'preview'
      ? storageServiceClient.artifacts.visitorPreview(documentId, {})
      : storageServiceClient.artifacts.publicView(documentId, {})
  );
}

/** Report a public page; its owner's team admins review it. */
export async function reportArtifact(documentId: string, reason: string) {
  await throwOnErr(() =>
    storageServiceClient.artifacts.report(documentId, { reason })
  );
}

/**
 * Whether the caller's team allows public artifact links. Off when they
 * have no team, or while `enabled` is false.
 */
export function useArtifactTeamSettings(enabled: Accessor<boolean>) {
  return useQuery(
    () => ({
      queryKey: artifactKeys.teamSettings.queryKey,
      queryFn: async () =>
        await throwOnErr(() => storageServiceClient.artifacts.teamSettings()),
      enabled: enabled(),
    }),
    () => queryClient
  );
}

/** Turn the team's public artifact links on or off. */
export function useUpdateArtifactTeamSettings() {
  return useMutation(
    () => ({
      mutationFn: async (publicLinksEnabled: boolean) =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.updateTeamSettings({
            publicLinksEnabled,
          })
        ),
      onSuccess: (settings) =>
        queryClient.setQueryData(artifactKeys.teamSettings.queryKey, settings),
    }),
    () => queryClient
  );
}

/** Open reports of the team's public pages, for team admins. */
export function useArtifactReports(enabled: Accessor<boolean>) {
  return useQuery(
    () => ({
      queryKey: artifactKeys.reports.queryKey,
      queryFn: async () =>
        (await throwOnErr(() => storageServiceClient.artifacts.reports()))
          .reports,
      enabled: enabled(),
    }),
    () => queryClient
  );
}

/** Take a reported page down or keep it, closing its open reports. */
export function useReviewArtifactReports() {
  return useMutation(
    () => ({
      mutationFn: async (args: {
        documentId: string;
        decision: ArtifactReportDecision;
      }) =>
        await throwOnErr(() =>
          storageServiceClient.artifacts.reviewReports(
            args.documentId,
            args.decision
          )
        ),
      onSettled: () =>
        queryClient.invalidateQueries({
          queryKey: artifactKeys.reports.queryKey,
        }),
    }),
    () => queryClient
  );
}
