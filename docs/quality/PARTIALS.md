# Partial specs per platform

Generated from `status/*.json`: each spec in scope that a platform marks partial, built but untested, or missing, with the reason its status note gives. Specs set aside as roadmap or not applicable are left out.

## iPhone (0)

Every spec in scope is done.

## Mac (2)

| Spec | Status | Why |
| --- | --- | --- |
| 152 Interruption par un appel ou le système | partial | No interruption API |
| 274 Code secret et authentification locale | partial | The system draws the Touch ID and password prompt outside the app and no UI test can answer it, so that step stays unproven. The app's side runs in unit tests with the check behind PersonCheck and a stub answering success, failure, cancel and lockout: the room opens and closes again in the background, a failure says "Not recognised. Try again.", a cancel says nothing, a lockout says Unlock now asks for the device passcode and the next check opens the room, and taking a lock off needs the check. |

## Android (1)

| Spec | Status | Why |
| --- | --- | --- |
| 293 Budgets de performance mesurables | partial | Measured with atrace on the emulator (software GPU, 2 cores), on core 3a3e39c, with trace sections around the queue call, the host's save and its seal, write and sync, plus scheduler events. Local feedback: median 13 to 15 ms. Opening a held room: 168 to 235 ms. A send makes 6 saves of the whole state (queue, draft cleared, sync, read mark). Before: sealing through the Keystore took 1 to 20 ms per save, median save 9.0 ms. Now the blob is sealed with a data key the Keystore seals once: sealing 0.2 to 0.6 ms, median save 3.0 to 5.6 ms, fsync 1 to 3 ms with a tail of 16 to 47 ms from the virtual disk. Inside queueText the core runs 2 to 4 ms of CPU; the slow queues (30 to 50 ms) are the thread waiting about 30 ms for a CPU while the main and render threads draw, or asleep in fsync. Optimistic text on screen: 91 to 184 ms, median about 120 ms, unchanged within the emulator's noise, since the critical path is the 2 core CPU contention and the 47 to 52 ms frame that composes the new bubble on the software GPU. |

## Web (0)

Every spec in scope is done.

## Linux (1)

| Spec | Status | Why |
| --- | --- | --- |
| 107 Feedback de sélection de l'emoji | partial | The chosen emoji is marked and the pill appears at once (g18-double-tap); a desktop has no haptics to give. |

## Windows (57)

| Spec | Status | Why |
| --- | --- | --- |
| 004 Système d'espacement | built untested | Space1 to Space6 on a 4 based scale and padding tokens in XAML; some views built in code still set 8 or 12 inline. The app builds on Windows in CI; the screen itself has not been run. |
| 007 Séparation entre contenu et commandes | built untested | Bubbles carry no permanent controls; the actions button appears on hover only, header commands are icons. The app builds on Windows in CI; the screen itself has not been run. |
| 008 Zones tactiles invisibles | built untested | Icon buttons have a 40 px minimum hit area; WinUI controls keep their own sizes. The app builds on Windows in CI; the screen itself has not been run. |
| 009 Alignements optiques | built untested | Optical offsets from the design tokens (PlayGlyphOffset, SendGlyphOffset, BadgeValuePadding, RoundButtonBadgeMargin), scaled with the glyph size. The send arrow (w2-01-editing) and the play triangle (w4-05-video-bubble) look centred. The unread dot was stretched into a tall oval (w3-01-pinned-unread); d89be7e centres it, to be seen in the next run's w3-01 screen. |
| 012 Synchronisation du thème | built untested | Colours come through ThemeResource; bubbles, wallpaper and waveforms are drawn again on ActualThemeChanged, so a live theme change updates existing rows. The app builds on Windows in CI; the screen itself has not been run. |
| 015 Feedback visuel à la pression | built untested | WinUI pressed and pointer over states on every button, chip and row. The app builds on Windows in CI; the screen itself has not been run. |
| 016 Distinction entre états | built untested | Busy states on onboarding, New room and Join; sending never waits, so the composer has none. The app builds on Windows in CI; the screen itself has not been run. |
| 017 Animation fonctionnelle | built untested | Reaction pills scale 0.85 to 1 in 180 ms, the viewer grows in, flyouts and dialogs animate; new bubbles appear without a transition. The app builds on Windows in CI; the screen itself has not been run. The motion values and the removal of movement when Windows asks for fewer animations are rule tested (MotionTests). |
| 018 Interruption des animations | built untested | Implicit scale and opacity transitions retarget when interrupted; no custom long animations. The app builds on Windows in CI; the screen itself has not been run. The motion values and the removal of movement when Windows asks for fewer animations are rule tested (MotionTests). |
| 026 Avatars chargés progressivement | built untested | PersonPicture shows initials, then the room photo or the peer photo once decoded at row size, cached by photo id. The app builds on Windows in CI; the screen itself has not been run. |
| 064 Validation du contenu saisissable | built untested | Only blank text is refused; text goes as written (OnlyBlankTextIsRefused). The session test against a live relay passes on Windows (a text with leading spaces and a line break goes as written). The app builds on Windows in CI; the screen itself has not been run. |
| 070 Persistance locale du brouillon | built untested | The draft is kept per room in the core with the message it answers, saved at once when a reply is picked or dropped and every 400 ms while typing; it shows in the room list and comes back on reopening the room (run 49180234688, screens r-04-draft). After a restart the text and Replying to You come back; the room reopening at the reading place failed in that run and is fixed in commit 4980ba8. |
| 089 Échec explicite d'envoi | built untested | Failed marker on the bubble with Not sent, Retry and Discard, for a message the relay refused; rule tests check that only a refused message of the person offers them and that receipts leave it refused. Not provable on the runner: a refusal cannot be caused there, since the core retries on network errors and syncs a removal before it sends again. |
| 098 Gestion des événements reçus dans le désordre | built untested | Every change replaces the message by id with the core state. The app builds on Windows in CI; the screen itself has not been run. |
| 100 Machine d'états des messages | built untested | Bubble state from delivery, failure, editedAt, deleted, reactions, pin, star and expiry. The app builds on Windows in CI; the screen itself has not been run. |
| 102 Déclenchement rapide par double toucher | built untested | Double tap on touch reacts with the first quick emoji. The app builds on Windows in CI; the screen itself has not been run. |
| 104 Placement intelligent du sélecteur | built untested | The flyout places itself above or below so it stays in the window. The app builds on Windows in CI; the screen itself has not been run. |
| 118 Retrait d'une réaction | built untested | A pill that goes shrinks and fades before it is removed. The app builds on Windows in CI; the screen itself has not been run. |
| 120 Notifications et erreurs des réactions | built untested | ReactionReceived shows a notification; a refused reaction is worded in the notice bar. The app builds on Windows in CI; the screen itself has not been run. The content each notification shows and what a click or a reply does are rule tested (NotificationRulesTests). |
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
| 162 Animation d'ouverture du menu | built untested | MenuFlyout opening animation of WinUI. The app builds on Windows in CI; the screen itself has not been run. The motion values and the removal of movement when Windows asks for fewer animations are rule tested (MotionTests). |
| 179 Lecture vidéo intégrée | built untested | A video made on the runner is sent, its bubble shows the thumbnail, the duration and a play button, and it opens in the viewer (outcomes.txt). Playback is not proven: the viewer screenshot shows the transport controls still loading at 0:00:00 over a black frame. |
| 196 Animation des résultats du sondage | built untested | Bars and counts per option, the person choice marked; the card is drawn again on each update without a transition from the old value. The app builds on Windows in CI; the screen itself has not been run. The motion values and the removal of movement when Windows asks for fewer animations are rule tested (MotionTests). |
| 197 Détails et confidentialité des votes | built untested | Voters per option in a sheet. The app builds on Windows in CI; the screen itself has not been run. |
| 269 Notifications par conversation | built untested | One Windows notification per room, grouped and replaced, with the last three lines; notifies decides. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). The content each notification shows and what a click or a reply does are rule tested (NotificationRulesTests). |
| 270 Réponse depuis une notification | built untested | Reply box and button on the notification; the reply goes through queue_text, also when the notification launched the app. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). The content each notification shows and what a click or a reply does are rule tested (NotificationRulesTests). |
| 271 Synchronisation de l'état des notifications | built untested | RoomUpdated with unread 0 on any device removes the room notifications. Not provable in CI: the runner's shell showed no toast for the message from another room (screen 35-no-toast). The content each notification shows and what a click or a reply does are rule tested (NotificationRulesTests). |
| 274 Code secret et authentification locale | built untested | Windows Hello through UserConsentVerifier for the window. The app's handling of verified, failed and canceled is walked with the answer given at launch (run 49257961169, lk screens); Hello itself cannot run on the runner. |
| 285 Modèle événementiel et source de vérité | built untested | No core test names this projection rule as such: reactions converge (changes.rs reactions_count_once_per_person_and_converge) and receipts project (messages.rs a_text_shows_delivered_once_received_and_read_once_read), and the app reads counts from RoomInfo without its own copy, but no single test proves the whole. |
| 287 Transactions atomiques locales | built untested | No core test simulates a crash between writes; the core saves its state whole, and no test names that. |
| 290 Ancrage du scroll pendant les mutations | built untested | Rows change in place by key with KeyedSync and the ScrollViewer anchors the viewport (KeyedSyncKeepsRowsThatStayAndPlacesNewOnes). Its rule test passes on Windows in CI. The app builds on Windows in CI; the screen itself has not been run. |
| 291 Cache multimédia multiniveau | built untested | No core test covers caching; the app's memory caches are rule tested (TheCacheDropsTheLeastRecentlyUsedPastItsBudget), the store and eviction across levels are not. |
| 292 Ordonnancement des traitements | built untested | This is the app's own scheduling (preparation off the UI thread, layout when idle); no core test applies, and none in the app names it. |
| 298 Compatibilité et fonctions additionnelles | built untested | The unknown type part is proven in core/buccanet-protocol/src/envelope_tests.rs (an_unknown_type_brings_its_fallback_text, text_round_trips_and_unknown_types_are_tolerated); activation by capability, region or version has no test. |
| 299 Observabilité et tests de robustesse | built untested | Recovery from network loss is proven (messages.rs texts_written_while_the_network_is_down_go_out_in_order_once_it_is_back; joins.rs an_admin_that_stopped_while_letting_someone_in_finishes_the_welcome_on_its_next_start); measured frames, memory and crash telemetry have no test. |
| 300 Cohérence totale du produit | built untested | Not walked through: the app has not run. Strings, spacing and icons come from one catalogue, the tokens and one glyph list. The app builds on Windows in CI; the screen itself has not been run. |
