import asyncio
import unittest
from unittest.mock import AsyncMock, MagicMock, patch, sentinel

import transcriber
from livekit.agents import StopResponse, llm


def make_transcriber(http_client=sentinel.http_client):
    with (
        patch.object(transcriber.inference, "STT", return_value=sentinel.stt) as create_stt,
        patch.object(transcriber.Agent, "__init__", return_value=None) as init_agent,
    ):
        agent = transcriber.Transcriber(
            participant_identity="participant-id",
            channel_id="channel-id",
            http_client=http_client,
        )
    return agent, create_stt, init_agent


class TranscriberConfigurationTest(unittest.TestCase):
    def test_transcribes_with_assemblyai_detecting_the_language(self):
        _, create_stt, init_agent = make_transcriber()

        create_stt.assert_called_once()
        args, kwargs = create_stt.call_args
        self.assertEqual(args, ("assemblyai/assemblyai-stt-3-7-realtime-agent",))
        # A language would turn off detection and code-switching.
        self.assertNotIn("language", kwargs)
        self.assertEqual(kwargs["extra_kwargs"]["max_turn_silence"], 1000)
        init_agent.assert_called_once_with(
            instructions="Transcribe user speech.",
            stt=sentinel.stt,
        )


class DiarizedSpeakerTest(unittest.TestCase):
    def test_turn_too_short_to_embed_keeps_the_previous_speaker(self):
        http_client = MagicMock()
        http_client.post = AsyncMock()
        agent, _, _ = make_transcriber(http_client)
        embeddings = [[1.0, 0.0, 0.0], None]

        async def complete_turns():
            with patch.object(
                agent,
                "_compute_voice_embedding",
                AsyncMock(side_effect=embeddings),
            ):
                for text in ("first long turn", "yeah"):
                    message = llm.ChatMessage(role="user", content=[text])
                    with self.assertRaises(StopResponse):
                        await agent.on_user_turn_completed(llm.ChatContext(), message)

        asyncio.run(complete_turns())

        posted = [call.kwargs["json"] for call in http_client.post.call_args_list]
        self.assertEqual([segment["content"] for segment in posted], ["first long turn", "yeah"])
        self.assertIsNotNone(posted[0]["diarizedSpeakerId"])
        self.assertEqual(posted[1]["diarizedSpeakerId"], posted[0]["diarizedSpeakerId"])


if __name__ == "__main__":
    unittest.main()
