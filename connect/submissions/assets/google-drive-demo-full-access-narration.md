# Google Drive demo, full access: narration

Voiceover for [google-drive-demo-full-access.mp4](https://github.com/macro-inc/macro-connect/blob/23e9394f8104cf3c5c2407fb950b0485ab41acd2/submissions/assets/google-drive-demo-full-access.mp4), 2m13s, on YouTube Unlisted at https://youtu.be/6rXbjreI4-E. Voice: Inworld TTS-2, Grayson. Shot on Macro dev as connect@ on 2026-11-06. Replaces the older cuts on the form's link. No IDs, scope names, or URLs are read aloud; the consent screen and the client ID in the address bar stay in shot.

Picture: two takes at 10 fps. Waits for the assistant are cut and a few short holds are added under the lines, so the clock in the chat jumps. Nothing else is edited. Audio: each line rendered alone and placed at its start, loudnorm, AAC 128k mono. Measured -16.7 LUFS, peak -1.3 dBFS. Checked with a Nova-3 transcript of the mix, each line heard within 0.5 s of its slot, and frames across the cut.

Files: three Google Docs written in Docs' own UI before consent, so the app made none of them. After the take, Google's side agreed: the plan's export read April 9, and the draft opened on "File is in trash".

| Start | End | On screen | Line |
| --- | --- | --- | --- |
| 0:00.2 | 0:09.8 | Settings, Integrations; search for Google Drive, status empty; Connect | This is Macro, on our dev environment, signed in with a test account. I want its assistant working in my Google Drive, so I find Drive in integrations and hit connect. |
| 0:10.6 | 0:15.8 | Google's account chooser, "to continue to Macro Connect", client ID in the address bar | Google asks which account, and it says who's asking. That's us, Macro Connect. |
| 0:16.6 | 0:25.9 | Consent: Macro Connect, the one line for all of Drive | Here's the ask, and it's a big one: all of my Drive. That's on purpose. I want the assistant on the files I already have, not just ones it made itself. |
| 0:27.1 | 0:30.7 | Address bar scrolled to the client ID on the consent step | Up top, that's the same app asking, all the way through. |
| 0:32.1 | 0:35.6 | Allow; row Connected, toast | I'll allow it. Back in Macro, Drive's connected. |
| 0:36.4 | 0:47.9 | New agent chat; prompt typed and sent | Now let's use it. Earlier I wrote a few docs for a project called Juniper, right in Google Docs, before any of this was connected. I'm not giving the assistant a link or a file name. I just ask. |
| 0:48.7 | 0:52.5 | Answer: three docs | There they are, all three. It went and looked across my Drive. |
| 0:53.7 | 0:57.4 | Steps opened: `search_files` | Open up the steps and you can see the actual call it made to Drive. |
| 0:58.7 | 1:01.3 | Second prompt sent | Let's read one. I ask when we launch. |
| 1:04.7 | 1:09.6 | Answer: March 12 | March twelfth, straight out of the doc. It even points out the doc doesn't give a year. |
| 1:10.9 | 1:12.4 | Steps opened: `read_file_content` | And there's the call that read it. |
| 1:13.7 | 1:17.7 | Third prompt sent | Say the date moves to April ninth. I just tell it to fix the plan. |
| 1:19.7 | 1:26.1 | Answer: changed to April 9 | It changed that one date and left the rest of the doc alone. And remember, this is a doc it never created. |
| 1:27.4 | 1:28.5 | Steps opened: `edit_google_doc` | There's the edit. |
| 1:29.8 | 1:34.5 | Fourth prompt sent | Next, that old kickoff draft. Nobody should be reading that, so delete it. |
| 1:35.8 | 1:40.1 | Answer: in the trash | Done. It's in Drive's trash, so you've got thirty days to change your mind. |
| 1:41.4 | 1:42.6 | Steps opened: `trash_file` | And there's that call. |
| 1:43.9 | 1:49.3 | Fifth prompt sent | I don't want to take its word for it, so I ask again. What's left, and what does the plan say? |
| 1:50.9 | 2:00.6 | Answer: two docs left, April 9 | Two docs left, and the plan says April ninth. So that's finding, reading, changing, and deleting, all from one conversation, on files that were already mine. |
| 2:01.9 | 2:11.7 | Answer, held | One more thing worth saying. Macro Connect doesn't keep your file contents. What the assistant reads goes to its AI model, and stays in this conversation's history in Macro. |
