# Recovery

formfabric autosaves the project and keeps a crash journal, so a killed engine process loses at most one autosave interval plus nothing that was logged.

## Where it lives

| Path | Holds |
| --- | --- |
| `backend/app/services/autosave.py` | the autosave loop (`FFB_AUTOSAVE_SECONDS`, default 180) |
| `backend/app/services/recovery.py` | the journal and the replay |
| `backend/app/routers/recovery.py` | `GET /api/recovery`, `POST /api/recovery/restore`, `POST /api/recovery/discard` |
| `backend/app/services/engine.py` | records each mutating command and cuts the log at an autosave |
| `frontend/src/shell/recovery.ts` | the Restore or Discard dialog |

## What is kept

In `[data dir]/autosave/`: `autosave.ffbrc`, journal.json (clean flag, start time, autosave time) and `journal.jsonl` (one line per mutating command: number, time, id, arguments). After a crash, the old journal moves to a recovery folder with a copy of the autosave and an info.json file.

Logged: every successful command that changed the project, except the ones named in `SKIP_IDS` (`file_save`, library changes, `component_save`, `fabric_export`, animation recording and playback, background jobs) and the `link.` commands (`SKIP_PREFIXES`). An argument over 8192 characters (a capture, an image) is left out of the log, and its command is then reported as one that could not be repeated. The log is cut when an autosave completes, so it always holds the commands since that autosave.

Repeated: Restore does not repeat everything that was logged. A command is repeated when its group (the part of its id before the dot) is in `REPLAY_PREFIXES` or its id is in `REPLAY_IDS`, and its id is not in `REPLAY_DENY`. The others are counted and listed with a reason: the `sim`, `export`, `cache`, `map` and `compare` groups, opening and importing files, commands that took the positions of the running simulation (`LIVE_IDS`), and the slow `hair_check` and `tissue_simulate` (`SLOW_IDS`). `LIVE_IDS` and `tissue_simulate` rewrite the autosave as soon as they have run (`_REBASE` in `engine.py`), so their result is kept in it; they are listed only when that save failed. `hair_check` changes nothing but the drawing, so it is not logged either.

## What you see

On the next start, after the catalogue loads, the window asks `GET /api/recovery`. If a crash was found a dialog above the launcher shows the autosave time and the number of logged commands with Restore and Discard. Restore opens the autosave (or starts empty when the crash came before the first autosave), replays the log (failures are listed, at most 20), writes a fresh autosave and clears the journal. Discard just clears it. All three routes need the window token. A clean shutdown marks the journal clean.

## Checked

The service was killed with signal 9 during `sim_start`; on restart it reported five logged commands and the restore replayed five of five, with the garment equal to the original apart from drape positions. Saved layouts survive restarts (they live in preferences, not the project).

## Limits

Drape positions are not journalled (they are not commands), so a restored garment is at its placed state. Replay depends on files that `file_open` and `library_insert` named still existing. A backend without the router answers 404, which shows once in the console.

## Contract

Logging and repeating are two separate filters, both in `backend/app/services/recovery.py`.

- A new mutating command is logged automatically. One that must not be logged goes in `SKIP_IDS`, or its prefix in `SKIP_PREFIXES`.
- A new command is repeated only when its group is in `REPLAY_PREFIXES` or its id is in `REPLAY_IDS`, so a new group has to be added there.
- A command in a repeated group that must not run again goes in `REPLAY_DENY`, with its reason in `NOT_REPEATED`. One that makes no undo step goes in `NO_UNDO_STEP`, so that a logged undo still meets the right step.
