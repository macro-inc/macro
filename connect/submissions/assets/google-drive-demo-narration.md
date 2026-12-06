# Google Drive demo: narration

Voiceover for [google-drive-demo-narrated.mp4](https://github.com/macro-inc/macro-connect/blob/23e9394f8104cf3c5c2407fb950b0485ab41acd2/submissions/assets/google-drive-demo-narrated.mp4). Picture is [google-drive-demo.mp4](https://github.com/macro-inc/macro-connect/blob/23e9394f8104cf3c5c2407fb950b0485ab41acd2/submissions/assets/google-drive-demo.mp4), stream-copied, frame for frame. Voice: Inworld TTS-2, Grayson. Claims come from the video and [connect/submissions/google.md](../google.md); the data-handling line is the form's wording. Words are spelled as spoken: "drive dot read only" is `drive.readonly`, "drive dot file" is `drive.file`.

Audio: each line rendered alone, placed at its start time, +2.9 dB through a limiter, AAC 96k mono. Measured -16.5 LUFS, peak -1.3 dBFS.

| Start | End | On screen | Line |
| --- | --- | --- | --- |
| 0:00.3 | 0:07.7 | Settings, Integrations; search for Google Drive, status empty | Macro Connect is the OAuth service behind Macro, an AI workspace from the same company. This is Macro's dev environment. |
| 0:07.9 | 0:16.7 | Google's account chooser: "to continue to Macro Connect", client_id=888284517869-... in the address bar | Drive wasn't connected. Connect opens Google's chooser. The app is named Macro Connect. The client ID starts eight eight eight, two eight four. |
| 0:16.9 | 0:26.1 | Consent: "Macro Connect wants access to your Google Account", first scope line | Consent. Macro Connect wants access to your Google Account. Two lines. See and download all your Google Drive files. That's drive dot read only. |
| 0:26.3 | 0:33.3 | Consent, second scope line; address bar selected | See, edit, create, and delete only the specific Google Drive files you use with this app. That's drive dot file. |
| 0:35.0 | 0:39.7 | Address bar scrolled to client_id=888284517869-... on the consent step | Same client ID at the consent step. Those two scopes are all it asks for. |
| 0:41.0 | 0:45.3 | Consent, still | This account got no unverified app screen, so the video doesn't show one. |
| 0:48.6 | 0:52.0 | Allow clicked; back in Macro, row spinning | Allow. Back in Macro, it finishes the connection. |
| 0:53.0 | 0:59.2 | Row reads Connected, toast "Google Drive connected" | Connected. That M C P tag means Macro Connect's own server, over Google's regular Drive API. |
| 0:59.3 | 1:08.0 | New agent chat; prompt typed | Now drive dot read only. New agent chat. The prompt: find my file called Drive API check doc, read it, and tell me what it says. |
| 1:08.4 | 1:23.0 | Agent working | The user asks by description, so no file has been picked yet. Drive dot file alone can't do this. We tested it on November fourth. Search didn't list a document made in Drive's own interface, and reading it returned, requested entity was not found. |
| 1:24.0 | 1:28.0 | search_files, then read_file_content; "The Drive file matched exactly" | It searches, says the Drive file matched exactly, and reads it. |
| 1:31.0 | 1:35.3 | Answer: "Hello from the API connector" | The answer. The whole document says, hello from the API connector. |
| 1:35.8 | 1:45.3 | Answer, held | Drive dot read only is the narrowest scope that does this, and it can't change or delete anything. Reads serve the user's own assistant session, or a routine they set up. |
| 1:54.0 | 1:57.2 | The doc open in Google Docs | Same document, in Google Docs. Same line. |
| 2:05.6 | 2:16.1 | Back in the chat; second prompt typed | Now drive dot file. The prompt: create a new Google Doc called Connect verification notes, twenty twenty six, eleven oh six, with one line saying what you read. |
| 2:17.0 | 2:29.9 | Agent working, create_file | Every write uses this scope, and it covers only files the app creates or opens, so the app can't write to the user's other files. Reading a PDF, Office, or image file also makes a temporary copy, then deletes it. |
| 2:30.8 | 2:47.1 | Answer: doc created, read back | Created, and read back. Macro Connect stores no file content. Macro sends results to the conversation's AI model providers and keeps them in its history. Macro's privacy policy applies Limited Use and excludes this data from training generalized AI models. |
| 2:50.0 | 2:54.0 | Drive search: the new doc, owner me, My Drive | Google Drive's own search finds it. Owner me, in My Drive. |
| 3:03.0 | 3:06.1 | The new doc open in Google Docs | And there's the one line it wrote, about the file it read. |
| 3:13.6 | 3:20.2 | Back to Settings, Integrations | This take shows Macro's side. It was shot before Disconnect started revoking at Google, so no revoke is shown. |
| 3:20.3 | 3:24.0 | Row menu, Disconnect, confirm dialog | Last step. Disconnect from the row's menu, then confirm. |
| 3:26.9 | 3:28.5 | Row back to Connect | The row's back to Connect. |
