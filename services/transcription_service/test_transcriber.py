import asyncio
import unittest
from datetime import datetime, timedelta, timezone
from unittest.mock import AsyncMock, MagicMock, patch, sentinel

import transcriber
from livekit.agents import StopResponse, UserStateChangedEvent, llm, stt
from livekit.agents.types import TimedString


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


def recording_http_client():
    http_client = MagicMock()
    http_client.post = AsyncMock(return_value=MagicMock())
    return http_client


def posted_segments(http_client):
    return [call.kwargs["json"] for call in http_client.post.call_args_list]


def final_transcript(text, start, end):
    """A FINAL whose words span `start`..`end` seconds of the STT stream."""
    words = [
        TimedString(word, start_time=start, end_time=end) for word in text.split()
    ]
    return stt.SpeechEvent(
        type=stt.SpeechEventType.FINAL_TRANSCRIPT,
        alternatives=[stt.SpeechData(language="pt", text=text, words=words)],
    )


async def receive_final(agent, event):
    """Run one FINAL through the agent's stt_node, as the session would."""

    async def provider_stt_node(self, audio, model_settings):
        yield event

    async def no_audio():
        return
        yield

    with patch.object(transcriber.Agent, "stt_node", provider_stt_node):
        async for _ in agent.stt_node(no_audio(), None):
            pass


async def complete_turn(agent, text):
    message = llm.ChatMessage(role="user", content=[text])
    try:
        await agent.on_user_turn_completed(llm.ChatContext(), message)
    except StopResponse:
        pass


class Clock(datetime):
    """Stands in for the transcriber's `datetime` so tests set "now"."""

    current = datetime(2026, 1, 1, 12, 0, tzinfo=timezone.utc)

    @classmethod
    def now(cls, tz=None):
        return cls.current


def heard_speech_at(agent, at):
    agent._on_user_state_changed(
        UserStateChangedEvent(
            old_state="listening", new_state="speaking", created_at=at.timestamp()
        )
    )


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


class SegmentTimingTest(unittest.TestCase):
    def setUp(self):
        patcher = patch.object(transcriber, "datetime", Clock)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.start = Clock.current

    def at(self, seconds):
        return self.start + timedelta(seconds=seconds)

    def test_segment_starts_at_the_speech_onset_not_the_stream_start(self):
        http_client = recording_http_client()
        agent, _, _ = make_transcriber(http_client)

        async def run():
            # The participant is silent for 10 s, then speaks for 2 s; the
            # model reports the turn from the stream's offset 0.0.
            heard_speech_at(agent, self.at(10))
            Clock.current = self.at(12)
            await receive_final(agent, final_transcript("bom dia a todos", 0.0, 12.0))
            await complete_turn(agent, "bom dia a todos")

        asyncio.run(run())

        [segment] = posted_segments(http_client)
        self.assertEqual(segment["startedAt"], self.at(10).isoformat())
        self.assertEqual(segment["endedAt"], self.at(12).isoformat())

    def test_noise_before_the_turn_does_not_become_its_start(self):
        http_client = recording_http_client()
        agent, _, _ = make_transcriber(http_client)

        async def run():
            # A cough at 5 s trips VAD but yields no text; speech starts at 10 s.
            heard_speech_at(agent, self.at(5))
            heard_speech_at(agent, self.at(10))
            Clock.current = self.at(12)
            await receive_final(agent, final_transcript("bom dia a todos", 0.0, 12.0))
            await complete_turn(agent, "bom dia a todos")

        asyncio.run(run())

        [segment] = posted_segments(http_client)
        self.assertEqual(segment["startedAt"], self.at(10).isoformat())

    def test_next_turns_onset_heard_before_completion_is_kept_for_it(self):
        http_client = recording_http_client()
        agent, _, _ = make_transcriber(http_client)

        async def run():
            heard_speech_at(agent, self.at(10))
            Clock.current = self.at(12)
            await receive_final(agent, final_transcript("primeira frase", 0.0, 12.0))
            # The second turn starts before the first turn's callback runs.
            heard_speech_at(agent, self.at(12.5))
            Clock.current = self.at(12.6)
            await complete_turn(agent, "primeira frase")

            # The model starts the second turn's words where the first ended.
            Clock.current = self.at(14)
            await receive_final(agent, final_transcript("segunda frase", 12.0, 14.0))
            await complete_turn(agent, "segunda frase")

        asyncio.run(run())

        first, second = posted_segments(http_client)
        self.assertEqual(first["startedAt"], self.at(10).isoformat())
        self.assertEqual(second["startedAt"], self.at(12.5).isoformat())
        self.assertEqual(second["endedAt"], self.at(14).isoformat())


class DiarizedSpeakerTest(unittest.TestCase):
    def test_turn_too_short_to_embed_keeps_the_previous_speaker(self):
        http_client = recording_http_client()
        agent, _, _ = make_transcriber(http_client)
        embeddings = [[1.0, 0.0, 0.0], None]

        async def complete_turns():
            with patch.object(
                agent,
                "_compute_voice_embedding",
                AsyncMock(side_effect=embeddings),
            ):
                for text in ("first long turn", "yeah"):
                    await complete_turn(agent, text)

        asyncio.run(complete_turns())

        posted = posted_segments(http_client)
        self.assertEqual([segment["content"] for segment in posted], ["first long turn", "yeah"])
        self.assertIsNotNone(posted[0]["diarizedSpeakerId"])
        self.assertEqual(posted[1]["diarizedSpeakerId"], posted[0]["diarizedSpeakerId"])


if __name__ == "__main__":
    unittest.main()
