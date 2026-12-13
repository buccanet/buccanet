# Partial specs per platform

Generated from `status/*.json`: each spec in scope that a platform marks partial, with the reason its status note gives. Specs set aside as roadmap or not applicable are left out.

## iPhone (11)

| Spec | Why partial |
| --- | --- |
| 016 Distinction entre états | Busy and disabled states exist; no shared selected, error and success model. |
| 017 Animation fonctionnelle | Motion tokens (micro, context, screen) drive the jump button, ticks, send button and list reordering; message insertion is not animated. |
| 026 Avatars chargés progressivement | Photo cache is still memory only. |
| 068 Fermeture du clavier | Bottom anchor on size changes needs iOS 18 and macOS 15. |
| 135 Conservation des légendes au transfert | Forwarding sends attachments with their caption, as the sheet says; forwardNeedsDownload makes Forward explain that the attachments must be opened first. Not run live: the Mac file menu test could not run while the Mac was overloaded. |
| 174 Annulation et reprise d'un transfert | Same row on the iPhone; the live stop and resume run was on the Mac. |
| 210 Invitations à rejoindre un groupe | Invite links and join requests from earlier waves; no preview of the room before joining. |
| 214 Priorisation des notifications de groupe | Mentions and replies only per room or as the default of a kind; room details show "Default (…)" when notificationsChosen is false and "Use default" otherwise. Built and unit tested, not yet run live. |
| 218 Groupe d'annonces | An admins only room serves as an announcement group; no separate announcement type. |
| 272 Paramètres de notification granulaires | Profile, Notifications: Direct chats and Groups levels and a Reactions switch (setNotificationDefaults), and what the system allows read from UNUserNotificationCenter with a way to its settings. Built and unit tested; the live run stopped at this screen. |
| 290 Ancrage du scroll pendant les mutations | Anchoring through defaultScrollAnchor for size changes on iOS 18 and macOS 15; iOS 17 and macOS 14 keep the offset only. |

## Android (13)

| Spec | Why partial |
| --- | --- |
| 009 Alignements optiques | No optical correction on the send arrow or the face stack yet. |
| 012 Synchronisation du thème | The window theme is still the dark platform theme, so a light phone can flash before Compose draws. |
| 015 Feedback visuel à la pression | A held message is tinted while its menu is open; rows ripple. No pressed state token set. |
| 016 Distinction entre états | Busy and disabled exist on buttons; selected, error and success are not tokens yet. |
| 017 Animation fonctionnelle | The jump button fades and scales; no duration tokens. |
| 018 Interruption des animations | Material menus and sheets only. |
| 106 Ouverture du catalogue complet | Full picker by category with search; the search reads the Unicode names, which are English. |
| 152 Interruption par un appel ou le système | Losing audio focus pauses the recording, so no silent time is counted. Built and compiled; not yet seen on the emulator, which the overloaded Mac killed five times. |
| 159 Capteur de proximité et sortie audio | The proximity sensor moves playback to the earpiece and darkens the screen; the emulator has no proximity sensor to test it. |
| 167 Recadrage non destructif | Crop frame with corner handles and quarter turns on a working copy; the turn and crop tools were opened, a crop was not dragged on the emulator. |
| 168 Annotation et dessin | Six outlined pens, Undo per stroke, Cancel and Done over the photo; adb draws only a dot under this load. |
| 177 Zoom et gestes de la visionneuse | Swiping moved to 2 of 2; pinch and double tap zoom are built but adb cannot pinch or tap twice fast enough here. |
| 293 Budgets de performance mesurables | Measured with atrace on the emulator (software GPU, 2 cores), on core 3a3e39c, with trace sections around the queue call, the host's save and its seal, write and sync, plus scheduler events. Local feedback: median 13 to 15 ms. Opening a held room: 168 to 235 ms. A send makes 6 saves of the whole state: 1 keeping the draft typed before it, 1 inside queueText that also clears the draft, and 4 after the bubble is on screen (sealing, credential counters, the relay's acceptance). The app no longer writes the empty draft after a send, and draft writes go through the same ordered queue as the texts, so an older draft cannot land after the queue. Before: sealing through the Keystore took 1 to 20 ms per save, median save 9.0 ms. Now the blob is sealed with a data key the Keystore seals once: sealing 0.2 to 0.6 ms, median save 3.0 to 5.6 ms, fsync 1 to 3 ms with a tail of 16 to 47 ms from the virtual disk. Inside queueText the core runs 2 to 4 ms of CPU; the slow queues (30 to 50 ms) are the thread waiting about 30 ms for a CPU while the main and render threads draw, or asleep in fsync. Optimistic text on screen: 91 to 184 ms, median about 120 ms, unchanged within the emulator's noise, since the critical path is the 2 core CPU contention and the 47 to 52 ms frame that composes the new bubble on the software GPU. |

## Web (15)

| Spec | Why partial |
| --- | --- |
| 009 Alignements optiques | Icons replace text glyphs and align on their grid; no per icon optical offsets yet. |
| 016 Distinction entre états | Normal, pressed, disabled and busy states exist; Send never waits since the outbox answers at once; no shared success state. |
| 018 Interruption des animations | Entry transitions use CSS transitions with @starting-style, which reverse from where they stand; closing still unmounts without an exit animation. |
| 061 Champ de saisie toujours accessible | Composer pinned under the conversation with safe area padding; no visualViewport handling of the mobile keyboard. |
| 068 Fermeture du clavier | Keyboard closing is left to the browser; the list stays at its foot through its resize handling. |
| 089 Échec explicite d'envoi | A refused message shows the reason with Retry and Discard on the bubble, and network failures stay pending and retry by themselves; the refused state was not produced against the local relay, so it is built but not observed live. |
| 107 Feedback de sélection de l'emoji | The pill pops in at 0.85 to 1 scale; no flying emoji from the picker to the pill. |
| 152 Interruption par un appel ou le système | The browser ends the recording when the microphone goes away; no call interruption on the web. |
| 163 Sélecteur de galerie performant | The browser's own file chooser stands for the gallery. |
| 277 Paramètres de visibilité personnelle | Typing, read receipts and presence are shared both ways from the Privacy dialog, from wave 1; no per contact visibility. |
| 292 Ordonnancement des traitements | Photos, thumbnails and video encoding run in workers, and a search that is left no longer updates the page; the core call itself runs to its end. |
| 294 Accessibilité complète | Controls carry names, roles and states, messages are labelled with author and time, large text and reduced motion are followed; no forced colors pass yet. |
| 295 Internationalisation réelle | Every visible string goes through typed English and French catalogues with plurals, lists and Intl dates; layout uses logical directions; no right to left language in the catalogue yet; SDK error texts stay English. |
| 298 Compatibilité et fonctions additionnelles | Unsupported messages show their text with an update note; not produced live against the local relay. |
| 300 Cohérence totale du produit | Screens walked in both themes; wording, spacing and icons line up, with the Settings dialog now holding notifications and privacy. |

## Linux (23)

| Spec | Why partial |
| --- | --- |
| 006 Iconographie homogène | Header actions, send, jump and ticks use symbolic icons with tooltips; Contacts and Devices stay text buttons in the sidebar footer. |
| 007 Séparation entre contenu et commandes | Messages carry no permanent controls except Retry and Discard on a failed one; People and Invite stay in the header as icon buttons. |
| 008 Zones tactiles invisibles | libadwaita button sizes, no enlarged hit areas beyond them. |
| 009 Alignements optiques | Toolkit alignment; the jump icon is centred in its button, no further optical corrections. |
| 016 Distinction entre états | Pending, sent, delivered, read and failed are explicit message states; dialog buttons still lack a busy state. |
| 017 Animation fonctionnelle | The jump button fades in 150 ms; list insertions are not animated. |
| 098 Gestion des événements reçus dans le désordre | Messages merge by id, keeping the copy that got further; not tested with events out of order. |
| 101 Déclenchement par pression longue | Right click and the hover button open the actions; long press is wired for touch screens, not tested on one. |
| 102 Déclenchement rapide par double toucher | A double tap on a touch screen reacts with the first quick emoji; not tested on a touch screen. |
| 107 Feedback de sélection de l'emoji | The chosen emoji is marked and the pill appears; no haptics on a desktop. |
| 113 Passage de 9 à 10 réactions | Counts use tabular figures and the pill widens with them, below the bubble and clear of the time; a count past 9 was not reached live, since a person holds one reaction and two app users were on the bench. |
| 124 Réponse par glissement horizontal | A swipe right on a touch screen replies; not tested on a touch screen. |
| 125 Arbitrage entre glissement et scroll | The swipe needs a mostly horizontal drag; not tested on a touch screen. |
| 126 Seuil et feedback du geste de réponse | 64 pixels to reply; no visual follow of the finger. |
| 162 Animation d'ouverture du menu | The menu opens with GTK's popover animation. |
| 163 Sélecteur de galerie performant | The system file chooser, filtered to photos and videos; no in app gallery. |
| 167 Recadrage non destructif | Crop and rotate change the working copy; strokes have Undo, a crop does not. |
| 177 Zoom et gestes de la visionneuse | Double click, Ctrl and the wheel and the keys zoom; pinch is wired, not tested on a touch screen. |
| 178 Fermeture interactive d'une image | Escape closes; a swipe down closes on a touch screen, not tested. |
| 182 Historique des emojis récents | GTK's chooser shows recently used emoji first and keeps the chosen skin tone; it orders by recency only, with no frequency weighting. |
| 218 Groupe d'annonces | An announcement room is a room where only admins write. |
| 293 Budgets de performance mesurables | Measured with BUCCANET_TIMINGS on the bench: a held conversation opens in 32 to 85 ms (343 ms the first time after start); an optimistic message shows in 16 to 54 ms (161 ms the first); the message menu takes 51 to 165 ms because it waits on message_actions from the core, over the 50 ms local budget. |
| 298 Compatibilité et fonctions additionnelles | Unsupported messages show their text with Update Buccanet to see this message; no such message was seen live. |

## Mac (33)

| Spec | Why partial |
| --- | --- |
| 016 Distinction entre états | Busy and disabled states exist; no shared selected, error and success model. |
| 017 Animation fonctionnelle | Motion tokens (micro, context, screen) drive the jump button, ticks, send button and list reordering; message insertion is not animated. |
| 026 Avatars chargés progressivement | Photo cache is still memory only. |
| 034 Conversations archivées | Archive entry appeared in the Mac run; archive screen not shot. |
| 036 Filtres de conversations | Chips render; switching not exercised on Mac. |
| 037 Listes personnalisées | Built, not exercised. |
| 068 Fermeture du clavier | Bottom anchor on size changes needs iOS 18 and macOS 15. |
| 151 Brouillon vocal persistant | Same store and views on the Mac; MediaUITests ran on the iPhone. |
| 152 Interruption par un appel ou le système | No interruption API |
| 195 Choix unique ou multiple | Single or multiple choice; a single vote replaces the previous in one call. Built on the Mac from the same views; not run live there. |
| 196 Animation des résultats du sondage | Bars and counts animate to the values the core aggregates. Built on the Mac from the same views; not run live there. |
| 198 Clôture et modification d'un sondage | Same views on the Mac; the deadline now holds while ahead and snaps into its range (unit tested). The live Mac run stopped at Send, reported off screen at a negative position, with no window snapshots taken, so the cause is not seen yet. |
| 199 Événements dans les conversations | Event card with title, time in the person's zone, place, description and counts; updates replace the card. Built on the Mac from the same views; not run live there. |
| 205 Fiche d'un participant | An avatar, a mention or a member row opens the member: private chat or contact, safety number, admin actions, Report, Block. Built on the Mac from the same views; not run live there. |
| 207 Rôles administratifs | Admin badge; admin actions show only to admins, the core checks again. Built on the Mac from the same views; not run live there. |
| 209 Groupe en lecture seule | "Only admins can send messages" replaces the composer when mayWrite is false; reactions and votes still work. Built on the Mac from the same views; not run live there. |
| 210 Invitations à rejoindre un groupe | Invite links and join requests from earlier waves; no preview of the room before joining. |
| 213 Mentions collectives | @everyone is offered to admins in the picker and highlighted when mentionsAll is set. Built on the Mac from the same views; not run live there. |
| 214 Priorisation des notifications de groupe | Mentions and replies only per room or as the default of a kind; room details show "Default (…)" when notificationsChosen is false and "Use default" otherwise. Built and unit tested, not yet run live. |
| 218 Groupe d'annonces | An admins only room serves as an announcement group; no separate announcement type. Built on the Mac from the same views; not run live there. |
| 219 Quitter un groupe | Leave asks first and says what happens; the room leaves the list. Built on the Mac from the same views; not run live there. |
| 264 Filtres par type de contenu | Same views; not run on the Mac. |
| 265 Recherche dans une conversation | Command F built, not exercised. |
| 267 Recherche temporelle | Built, not exercised. |
| 269 Notifications par conversation | Same Alerts code; Notification Center not driven. |
| 270 Réponse depuis une notification | Same code, not driven. |
| 272 Paramètres de notification granulaires | Profile, Notifications: Direct chats and Groups levels and a Reactions switch (setNotificationDefaults), and what the system allows read from UNUserNotificationCenter with a way to its settings. Built and unit tested; the live run stopped at this screen. |
| 273 Verrouillage d'une conversation | Built, not exercised. |
| 274 Code secret et authentification locale | Touch ID or password; the system prompt cannot be answered by UI tests. |
| 278 Blocage et signalement | Report and Block are separate in the member sheet, each asking first and saying what happens. Built on the Mac from the same views; not run live there. |
| 280 Vérification de sécurité et chiffrement | 60 digits in 12 groups and Mark as verified; no QR on the Mac. Built on the Mac from the same views; not run live there. |
| 290 Ancrage du scroll pendant les mutations | Anchoring through defaultScrollAnchor for size changes on iOS 18 and macOS 15; iOS 17 and macOS 14 keep the offset only. |
| 294 Accessibilité complète | Same code as the iPhone, unit tested. The scripted VoiceOver pass did not run: osascript to VoiceOver hung instead of answering, so AppleScript control of VoiceOver is not on yet on this Mac. |
