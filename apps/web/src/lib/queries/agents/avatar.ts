import { staticFileIdEndpoint } from '@core/constant/servers';
import { throwOnErr } from '@core/util/result';
import { uploadFile } from '@core/util/upload';
import { botKeys, botProfileKeys } from '@queries/bots/keys';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { Agent } from '@service-storage/generated/schemas/agent';
import { useMutation } from '@tanstack/solid-query';
import { agentKeys } from './keys';

const MAX_AVATAR_SIZE = 16 * 1000 * 1000;

/** Store image bytes separately so agent saves contain only a durable URL. */
export function useUploadAgentAvatarMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (file: File) => {
      if (file.size > MAX_AVATAR_SIZE) {
        throw new Error('Image size too large (maximum 16 MB)');
      }
      // The shared pipeline converts HEIC photos and holds automatic reloads
      // while the image is being uploaded.
      const result = await uploadFile(file, 'static');
      if (result.failed) throw result.error;
      return staticFileIdEndpoint(result.id);
    },
  }));
}

/**
 * Gives an agent a picture of its own by setting its bot's avatar, so every
 * surface that draws the bot (mentions, messages, comments, the DM header)
 * shows it. Only the avatar changes; the rest of the agent is left as it is.
 */
export function useSetAgentAvatarMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (vars: { botId: string; avatarUrl: string }) =>
      await throwOnErr(() =>
        storageServiceClient.patchBot({
          bot_id: vars.botId,
          avatar_url: vars.avatarUrl,
        })
      ),
    onSuccess: async (bot) => {
      queryClient.setQueryData(botKeys.detail(bot.id).queryKey, bot);
      queryClient.setQueryData<Agent[]>(agentKeys.list.queryKey, (current) =>
        current?.map((agent) =>
          agent.bot.id === bot.id
            ? { ...agent, bot: { ...agent.bot, avatar_url: bot.avatar_url } }
            : agent
        )
      );
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: botKeys.list.queryKey }),
        queryClient.invalidateQueries({
          queryKey: botProfileKeys.detail(bot.id).queryKey,
        }),
      ]);
    },
  }));
}
