Hear what plays on your computer: its desktop and its browser's sound (a video, a stream, a call you opened in the browser). Speech is transcribed as it is said; music, animals and other sounds are described as they play.

`startListening(context, { purpose, listenFor?, until? })` starts one session, in your running process, between wakes: it ends on its own after {{mostMinutes}} minutes (or at `until`, an ISO instant, if sooner). `purpose` says why, in a sentence. `listenFor` says what should wake you ("a frog croaking", "the presenter says the demo is over"): you are woken when it is heard, when someone says your name, and when the session ends, at most {{wakesPerSession}} times besides the end. Starting while a session runs is refused: stop it first.

`stopListening(context)` ends it and returns `{ transcript, sounds, music, heard, recording }`: times are seconds from its start, and `recording` is the WAV's path on this computer, which you can attach to a message. `listeningNow(context)` says what is listening now, if anything.

While you listen, your screen and your owner's side panel show it. Listen only for a reason someone gave you, and say you are listening when people may be heard.
