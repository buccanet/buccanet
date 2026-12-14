# Partial specs per platform

Generated from `status/*.json`: each spec in scope that a platform marks partial, built but untested, or missing, with the reason its status note gives. Specs set aside as roadmap or not applicable are left out.

## iPhone (5)

| Spec | Status | Why |
| --- | --- | --- |
| 135 Conservation des légendes au transfert | partial | Forwarding sends attachments with their caption, as the sheet says; forwardNeedsDownload makes Forward explain that the attachments must be opened first. Not run live: the Mac file menu test could not run while the Mac was overloaded. |
| 174 Annulation et reprise d'un transfert | partial | Same row on the iPhone; the live stop and resume run was on the Mac. |
| 214 Priorisation des notifications de groupe | partial | Mentions and replies only per room or as the default of a kind; room details show "Default (…)" when notificationsChosen is false and "Use default" otherwise. Built and unit tested, not yet run live. |
| 218 Groupe d'annonces | partial | An admins only room serves as an announcement group; no separate announcement type. |
| 272 Paramètres de notification granulaires | partial | Profile, Notifications: Direct chats and Groups levels and a Reactions switch (setNotificationDefaults), and what the system allows read from UNUserNotificationCenter with a way to its settings. Built and unit tested; the live run stopped at this screen. |

## Mac (7)

| Spec | Status | Why |
| --- | --- | --- |
| 152 Interruption par un appel ou le système | partial | No interruption API |
| 214 Priorisation des notifications de groupe | partial | Mentions and replies only per room or as the default of a kind; room details show "Default (…)" when notificationsChosen is false and "Use default" otherwise. Built and unit tested, not yet run live. |
| 218 Groupe d'annonces | partial | An admins only room serves as an announcement group; no separate announcement type. |
| 219 Quitter un groupe | partial | Leave asks first and says what happens; the room leaves the list. Built on the Mac from the same views; not run live there. |
| 269 Notifications par conversation | partial | Same Alerts code; Notification Center not driven. |
| 270 Réponse depuis une notification | partial | Same code, not driven. |
| 274 Code secret et authentification locale | partial | Touch ID or password; the system prompt cannot be answered by UI tests. |

## Android (6)

| Spec | Status | Why |
| --- | --- | --- |
| 152 Interruption par un appel ou le système | partial | Losing audio focus pauses the recording, so no silent time is counted. Built and compiled; not yet seen on the emulator, which the overloaded Mac killed five times. Needs a real phone: an incoming call or another app taking audio focus during a recording. |
| 159 Capteur de proximité et sortie audio | partial | The proximity sensor moves playback to the earpiece and darkens the screen; the emulator has no proximity sensor to test it. |
| 167 Recadrage non destructif | partial | Crop frame with corner handles and quarter turns on a working copy; the turn and crop tools were opened, a crop was not dragged on the emulator. |
| 168 Annotation et dessin | partial | Six outlined pens, Undo per stroke, Cancel and Done over the photo; adb draws only a dot under this load. |
| 177 Zoom et gestes de la visionneuse | partial | Swiping moved to 2 of 2; pinch and double tap zoom are built but adb cannot pinch or tap twice fast enough here. |
| 293 Budgets de performance mesurables | partial | Measured with atrace on the emulator (software GPU, 2 cores), on core 3a3e39c, with trace sections around the queue call, the host's save and its seal, write and sync, plus scheduler events. Local feedback: median 13 to 15 ms. Opening a held room: 168 to 235 ms. A send makes 6 saves of the whole state (queue, draft cleared, sync, read mark). Before: sealing through the Keystore took 1 to 20 ms per save, median save 9.0 ms. Now the blob is sealed with a data key the Keystore seals once: sealing 0.2 to 0.6 ms, median save 3.0 to 5.6 ms, fsync 1 to 3 ms with a tail of 16 to 47 ms from the virtual disk. Inside queueText the core runs 2 to 4 ms of CPU; the slow queues (30 to 50 ms) are the thread waiting about 30 ms for a CPU while the main and render threads draw, or asleep in fsync. Optimistic text on screen: 91 to 184 ms, median about 120 ms, unchanged within the emulator's noise, since the critical path is the 2 core CPU contention and the 47 to 52 ms frame that composes the new bubble on the software GPU. |

## Web (0)

Every spec in scope is done.

## Linux (1)

| Spec | Status | Why |
| --- | --- | --- |
| 107 Feedback de sélection de l'emoji | partial | The chosen emoji is marked and the pill appears at once (g18-double-tap); a desktop has no haptics to give. |

## Windows (85)

| Spec | Status | Why |
| --- | --- | --- |
| 004 Système d'espacement | built untested | Space1 to Space6 on a 4 based scale and padding tokens in XAML; some views built in code still set 8 or 12 inline. The app builds on Windows in CI; the screen itself has not been run. |
| 007 Séparation entre contenu et commandes | built untested | Bubbles carry no permanent controls; the actions button appears on hover only, header commands are icons. The app builds on Windows in CI; the screen itself has not been run. |
| 008 Zones tactiles invisibles | built untested | Icon buttons have a 40 px minimum hit area; WinUI controls keep their own sizes. The app builds on Windows in CI; the screen itself has not been run. |
| 009 Alignements optiques | built untested | Optical offsets from the design tokens (PlayGlyphOffset, SendGlyphOffset, BadgeValuePadding, RoundButtonBadgeMargin), scaled with the glyph size. The send arrow (w2-01-editing) and the play triangle (w4-05-video-bubble) look centred. The unread dot was stretched into a tall oval (w3-01-pinned-unread); d89be7e centres it, to be seen in the next run's w3-01 screen. |
| 012 Synchronisation du thème | built untested | Colours come through ThemeResource; bubbles, wallpaper and waveforms are drawn again on ActualThemeChanged, so a live theme change updates existing rows. The app builds on Windows in CI; the screen itself has not been run. |
| 015 Feedback visuel à la pression | built untested | WinUI pressed and pointer over states on every button, chip and row. The app builds on Windows in CI; the screen itself has not been run. |
| 016 Distinction entre états | built untested | Busy states on onboarding, New room and Join; sending never waits, so the composer has none. The app builds on Windows in CI; the screen itself has not been run. |
| 017 Animation fonctionnelle | built untested | Reaction pills scale 0.85 to 1 in 180 ms, the viewer grows in, flyouts and dialogs animate; new bubbles appear without a transition. The app builds on Windows in CI; the screen itself has not been run. |
| 018 Interruption des animations | built untested | Implicit scale and opacity transitions retarget when interrupted; no custom long animations. The app builds on Windows in CI; the screen itself has not been run. |
| 023 Conservation de l'état des onglets | built untested | The list is brought in line by room id and never rebuilt; filter, archive and search text stay while the person moves between destinations. The app builds on Windows in CI; the screen itself has not been run. |
| 026 Avatars chargés progressivement | built untested | PersonPicture shows initials, then the room photo or the peer photo once decoded at row size, cached by photo id. The app builds on Windows in CI; the screen itself has not been run. |
| 040 Conservation du scroll de la liste | built untested | The list is never rebuilt and stays beside the room, so its scroll position and selection hold. The app builds on Windows in CI; the screen itself has not been run. |
| 043 Indicateur de présence | built untested | online for the other person of a direct chat only from the presence it shares, as Activity reports it (RecordingComesBeforeTypingAndOnlineOnlyInDirectChats). The app builds on Windows in CI; the screen itself has not been run. |
| 064 Validation du contenu saisissable | built untested | Only blank text is refused; text goes as written (OnlyBlankTextIsRefused). The session test against a live relay passes on Windows (a text with leading spaces and a line break goes as written). The app builds on Windows in CI; the screen itself has not been run. |
| 070 Persistance locale du brouillon | built untested | The draft is kept per room in the core with the message it answers, saved at once when a reply is picked or dropped and every 400 ms while typing; it shows in the room list and comes back on reopening the room (run 49180234688, screens r-04-draft). After a restart the text and Replying to You come back; the room reopening at the reading place failed in that run and is fixed in commit 4980ba8. |
| 072 Sélection et copie de texte | built untested | RichTextBlock with text selection; Copy in the menu and Ctrl+C. The app builds on Windows in CI; the screen itself has not been run. |
| 074 Prévisualisation des liens | built untested | With Link previews on in Settings, the device fetches the first link (title, description, thumbnail under 8 KB) after typing stops, shows it above the field and sends it with queue_with_preview; bubbles show linkPreview without reaching the site. The app builds on Windows in CI; the screen itself has not been run. |
| 080 Protection contre les doubles envois | built untested | The field clears before the call, so a second Enter has nothing to send; the core sends each id once. The app builds on Windows in CI; the screen itself has not been run. |
| 083 Deuxième coche | built untested | Two ticks once delivered, from Delivery events (TicksRiseAndNeverFall). Its rule test passes on Windows in CI. The app builds on Windows in CI; the screen itself has not been run. |
| 085 États indépendants du média | built untested | Attachments show their own transfer state and progress apart from the message ticks. The app builds on Windows in CI; the screen itself has not been run. |
| 087 Confidentialité des confirmations | built untested | Privacy for typing, read receipts and presence (set_privacy), reciprocal, from the menu. The app builds on Windows in CI; the screen itself has not been run. |
| 088 Absence de régression accidentelle | built untested | Ticks only rise, never fall (TicksRiseAndNeverFall). Its rule test passes on Windows in CI. The app builds on Windows in CI; the screen itself has not been run. |
| 089 Échec explicite d'envoi | built untested | Failed marker on the bubble with Not sent, Retry and Discard, for a message the relay refused; rule tests check that only a refused message of the person offers them and that receipts leave it refused. Not provable on the runner: a refusal cannot be caused there, since the core retries on network errors and syncs a removal before it sends again. |
| 090 Nouvelle tentative transparente | built untested | The core resends with backoff and on reconnect; Retry calls retry_message. The app builds on Windows in CI; the screen itself has not been run. |
| 098 Gestion des événements reçus dans le désordre | built untested | Every change replaces the message by id with the core state. The app builds on Windows in CI; the screen itself has not been run. |
| 100 Machine d'états des messages | built untested | Bubble state from delivery, failure, editedAt, deleted, reactions, pin, star and expiry. The app builds on Windows in CI; the screen itself has not been run. |
| 102 Déclenchement rapide par double toucher | built untested | Double tap on touch reacts with the first quick emoji. The app builds on Windows in CI; the screen itself has not been run. |
| 104 Placement intelligent du sélecteur | built untested | The flyout places itself above or below so it stays in the window. The app builds on Windows in CI; the screen itself has not been run. |
| 106 Ouverture du catalogue complet | built untested | More opens a picker with search in English and French (ReactionsAreFoundInEnglishAndFrenchWithoutAccents). Its rule test passes on Windows in CI. The app builds on Windows in CI; the screen itself has not been run. |
| 118 Retrait d'une réaction | built untested | A pill that goes shrinks and fades before it is removed. The app builds on Windows in CI; the screen itself has not been run. |
| 119 Synchronisation concurrente des réactions | built untested | The core merges reactions; the bubble takes its state by id. The app builds on Windows in CI; the screen itself has not been run. |
| 120 Notifications et erreurs des réactions | built untested | ReactionReceived shows a notification; a refused reaction is worded in the notice bar. The app builds on Windows in CI; the screen itself has not been run. |
| 121 Mise en évidence du message sélectionné | built untested | The pressed bubble stays in place while the other rows dim to 55%. The app builds on Windows in CI; the screen itself has not been run. |
| 124 Réponse par glissement horizontal | built untested | Swipe right on touch replies. The app builds on Windows in CI; the screen itself has not been run. |
| 125 Arbitrage entre glissement et scroll | built untested | Horizontal rails with system manipulation, so vertical pans scroll; mouse and pen do not swipe. The app builds on Windows in CI; the screen itself has not been run. |
| 126 Seuil et feedback du geste de réponse | built untested | Threshold of 56 px with the reply icon fading in and a cap at 80 px; no haptics on Windows. The app builds on Windows in CI; the screen itself has not been run. |
| 141 Démarrage immédiat de l'enregistrement | built untested | Holding the microphone starts MediaCapture recording at once; Enter or Space records hands free. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 142 Permission microphone au bon moment | built untested | Windows asks for the microphone the first time a recording starts; a refusal is worded with where to allow it. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 143 Compteur d'enregistrement | built untested | Timer during recording. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 144 Forme d'onde en temps réel | built untested | Live waveform from an AudioGraph frame output on the same microphone. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 145 Annulation par glissement | built untested | Slide left 120 px cancels. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 146 Verrouillage mains libres | built untested | Slide up 60 px locks. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 147 Arbitrage des gestes d'enregistrement | built untested | Locked wins over cancel once reached; releasing while not locked sends. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 148 Pause de l'enregistrement | built untested | Pause while locked (LowLagMediaRecording.PauseAsync). Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 149 Reprise de l'enregistrement | built untested | Resume while locked. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 150 Préécoute avant envoi | built untested | Stop to listen before sending. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 151 Brouillon vocal persistant | built untested | A recording or its preview stays on disk as the room's draft until sent or deleted, shows as "Draft: Voice message 0:11" in the room list and comes back on reopening the room. Rule tests cover the store across restarts and the list line. Rule tests pass on Windows in that run. Not provable in CI: the runner has no microphone, so no recording starts (outcomes.txt). |
| 152 Interruption par un appel ou le système | built untested | MediaCapture Failed, RecordLimitationExceeded and a change of the default microphone stop the recording into a preview that keeps what was recorded, with a notice. Rule tests cover the state change. Rule tests pass on Windows in that run. Not provable in CI: the runner has no microphone, so no recording starts (outcomes.txt). |
| 153 Bulle vocale identifiable | built untested | Voice bubble with play, waveform, length and speed. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 154 Progression de lecture de la forme d'onde | built untested | The waveform fills in the accent colour as it plays. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 155 Recherche d'une position audio | built untested | Slider over the waveform for a draggable position, with keyboard steps. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 156 Changement de vitesse | built untested | 1x, 1.5x and 2x. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 157 Lecture séquentielle des vocaux | built untested | The next voice messages of the room play in a row. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 158 Lecteur global hors conversation | built untested | Small player under the room list while the playing message is outside the open room. Not provable in CI: the runner has no microphone, and the walk saw the app say so in its notice (screen 32-voice). |
| 162 Animation d'ouverture du menu | built untested | MenuFlyout opening animation of WinUI. The app builds on Windows in CI; the screen itself has not been run. |
| 170 Choix de qualité du média | built untested | HD toggle: 3000 px instead of 1600. The app builds on Windows in CI; the screen itself has not been run. |
| 173 Indicateur d'envoi d'un média | built untested | Progress ring from Transfer events, both ways. The app builds on Windows in CI; the screen itself has not been run. |
| 174 Annulation et reprise d'un transfert | built untested | The person stops an upload with cancel_upload from the tile and resumes stopped or failed ones with resume_upload. The app builds on Windows in CI; the screen itself has not been run. |
| 177 Zoom et gestes de la visionneuse | built untested | Wheel, pinch and double tap zoom up to 6x. The app builds on Windows in CI; the screen itself has not been run. |
| 178 Fermeture interactive d'une image | built untested | Escape, the close button or a swipe down on touch closes it. The app builds on Windows in CI; the screen itself has not been run. |
| 179 Lecture vidéo intégrée | built untested | A video made on the runner is sent, its bubble shows the thumbnail, the duration and a play button, and it opens in the viewer (outcomes.txt). Playback is not proven: the viewer screenshot shows the transport controls still loading at 0:00:00 over a black frame. |
| 181 Panneau d'emojis | built untested | An emoji button beside the field opens the picker in a flyout; the choice goes in at the caret and the field keeps its text and focus. The app builds on Windows in CI; the screen itself has not been run. |
| 182 Historique des emojis récents | built untested | Recent emoji first, scored by count with a weight halving every week, kept as chosen (FrequentAndRecentEmojiComeFirst); no skin tone chooser of the app. The app builds on Windows in CI; the screen itself has not been run. |
| 183 Rendu des emojis complexes | built untested | Backspace removes a whole grapheme: flags, families and skin tones (BackspaceRemovesAWholeGrapheme). The app builds on Windows in CI; the screen itself has not been run. |
| 196 Animation des résultats du sondage | built untested | Bars and counts per option, the person choice marked; the card is drawn again on each update without a transition from the old value. The app builds on Windows in CI; the screen itself has not been run. |
| 197 Détails et confidentialité des votes | built untested | Voters per option in a sheet. The app builds on Windows in CI; the screen itself has not been run. |
| 267 Recherche temporelle | built untested | A date picker jumps with message_near. The app builds on Windows in CI; the screen itself has not been run. |
| 269 Notifications par conversation | built untested | One Windows notification per room, grouped and replaced, with the last three lines; notifies decides. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). |
| 270 Réponse depuis une notification | built untested | Reply box and button on the notification; the reply goes through queue_text, also when the notification launched the app. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). |
| 271 Synchronisation de l'état des notifications | built untested | RoomUpdated with unread 0 on any device removes the room notifications. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). |
| 273 Verrouillage d'une conversation | built untested | Lock a room; it opens only after Windows Hello, and previews and notifications say Locked or New message. Not provable in CI: Windows Hello is not set up on the runner, and the walk saw the app say how to set it up (screen 34-lock-no-hello). |
| 274 Code secret et authentification locale | built untested | Windows Hello (UserConsentVerifier for the window): face, fingerprint or PIN. Not provable in CI: Windows Hello is not set up on the runner, and the walk saw the app say how to set it up (screen 34-lock-no-hello). |
| 282 Architecture local-first | built untested | Opens on the saved state, sets the media folder, shows rooms and history from the device and runs the relay stream in the background. The session test against a live relay passes on Windows (the device reopens from its sealed state and lists its rooms). The app builds on Windows in CI; the screen itself has not been run. |
| 283 File d'opérations persistante | built untested | The core keeps the outbox; the app keys every change by message id. The app builds on Windows in CI; the screen itself has not been run. |
| 284 Synchronisation multi-appareils | built untested | Rows keyed by message id through IKeyIndexMapping, rooms by room id, attachments by attachment id. The app builds on Windows in CI; the screen itself has not been run. |
| 285 Modèle événementiel et source de vérité | built untested | Unread counts and marks are read from RoomInfo; the app keeps no counter of its own. The app builds on Windows in CI; the screen itself has not been run. |
| 286 Identifiants immuables | built untested | The core saves its state atomically; the app seals what it is handed with DPAPI and replaces the file whole. The app builds on Windows in CI; the screen itself has not been run. |
| 287 Transactions atomiques locales | built untested | Stable ids from the core key every list, never an index. The app builds on Windows in CI; the screen itself has not been run. |
| 288 Reconnexion et rattrapage | built untested | run reconnects with backoff and catches up; the outbox sends on reconnect; Connecting or Offline under the name. The app builds on Windows in CI; the screen itself has not been run. |
| 290 Ancrage du scroll pendant les mutations | built untested | Rows change in place by key with KeyedSync and the ScrollViewer anchors the viewport (KeyedSyncKeepsRowsThatStayAndPlacesNewOnes). Its rule test passes on Windows in CI. The app builds on Windows in CI; the screen itself has not been run. |
| 291 Cache multimédia multiniveau | built untested | Decoded pictures stay in memory caches bounded by size (64 MB for media, 8 MB for photos), least recently used first out (TheCacheDropsTheLeastRecentlyUsedPastItsBudget); bytes come from the media store. The app builds on Windows in CI; the screen itself has not been run. |
| 292 Ordonnancement des traitements | built untested | Preparation runs in Task.Run, pictures decode on the decode thread, timeline layout waits for an idle moment, and stale search answers are dropped. The app builds on Windows in CI; the screen itself has not been run. |
| 298 Compatibilité et fonctions additionnelles | built untested | unsupported shows its fallback text with Update Buccanet to see this message. The app builds on Windows in CI; the screen itself has not been run. |
| 299 Observabilité et tests de robustesse | built untested | Not exercised: the app has not run. The outbox and catch up come from the core; layout changes keep drafts. The app builds on Windows in CI; the screen itself has not been run. |
| 300 Cohérence totale du produit | built untested | Not walked through: the app has not run. Strings, spacing and icons come from one catalogue, the tokens and one glyph list. The app builds on Windows in CI; the screen itself has not been run. |
