import unittest
from unittest.mock import patch, sentinel

import transcriber


class TranscriberConfigurationTest(unittest.TestCase):
    def test_transcribes_with_assemblyai_detecting_the_language(self):
        with (
            patch.object(
                transcriber.inference,
                "STT",
                return_value=sentinel.stt,
            ) as create_stt,
            patch.object(transcriber.Agent, "__init__", return_value=None) as init_agent,
        ):
            transcriber.Transcriber(
                participant_identity="participant-id",
                channel_id="channel-id",
                http_client=sentinel.http_client,
            )

        create_stt.assert_called_once()
        args, kwargs = create_stt.call_args
        self.assertEqual(args, ("assemblyai/assemblyai-stt-3-7-realtime-agent",))
        # A language (or a language list) would turn off detection and
        # code-switching.
        self.assertNotIn("language", kwargs)
        self.assertNotIn("language_codes", kwargs["extra_kwargs"])
        self.assertEqual(kwargs["extra_kwargs"]["max_turn_silence"], 1000)
        init_agent.assert_called_once_with(
            instructions="Transcribe user speech.",
            stt=sentinel.stt,
        )


if __name__ == "__main__":
    unittest.main()
