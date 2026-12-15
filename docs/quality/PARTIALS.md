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

## Windows (8)

| Spec | Status | Why |
| --- | --- | --- |
| 142 Permission microphone au bon moment | built untested | Windows asks for the microphone the first time a recording starts; a refusal is worded with where to allow it. Not provable on the runner: it has no microphone, so Windows never asks for one and no device can fail or change; the walks record from a sound file instead. |
| 152 Interruption par un appel ou le système | built untested | An AudioGraph error, the recording limit and a change of the default microphone stop the recording into a preview that keeps what was recorded, with a notice. Rule tests cover the state change. Not provable on the runner: it has no microphone, so Windows never asks for one and no device can fail or change; the walks record from a sound file instead. |
| 153 Bulle vocale identifiable | built untested | Voice bubble with play, waveform, length and speed; a sent voice message shows as this bubble (screen vo-04b-voice-bubble). Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
| 154 Progression de lecture de la forme d'onde | built untested | The waveform fills in the accent colour as it plays. Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
| 155 Recherche d'une position audio | built untested | Slider over the waveform for a draggable position, with keyboard steps. Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
| 156 Changement de vitesse | built untested | 1x, 1.5x and 2x. Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
| 157 Lecture séquentielle des vocaux | built untested | The next voice messages of the room play in a row. Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
| 158 Lecteur global hors conversation | built untested | Small player under the room list while the playing message is outside the open room. Not provable on the runner: it has no audio output, so a voice message cannot play there; the walk sees the app say it cannot play (screen vo-05-cannot-play, run 49462507544). |
