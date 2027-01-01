# Worker

A worker is FormFabric's engine with no window. Another program on the same computer starts it for a job a person began there (drape, refit, record motion, export), gives it work over MCP, and stops it. FormCharacter is the first to use it. FormSculpt's worker takes the same words, prints the same ready line and stops the same ways, so one starter serves both.

## What it can and cannot touch

- It is a process of its own, with its own garment, data folder, port, lock and key. A garment open in the FormFabric window is in another process, and nothing a worker does can change it. The two run side by side.
- The rule for the open window is unchanged: a change another program asks of it still needs the person's yes there.
- Inside a worker, changes run without a question, because the garment belongs to the program that started it. Files are the limit: it reads and writes only in its own `Agent` folder and the folders named with `--allow`, never in the data folder of the person's own FormFabric (except that one's `Agent` folder), and it never replaces a file that exists.
- The switch *Allow outside agents* (Preferences, Plugins) covers it too. When the person turned that off, a worker does not start, and one that is running refuses every call. The person's FormFabric is the one in `FORMFABRIC_DATA_DIR`, or `Formfabric` in the home folder; a program that knows it is elsewhere sets that variable for the worker.
- No setting or environment variable turns a window's engine into a worker. Only the `worker` command makes one.

## Starting one

| Where | Command |
| --- | --- |
| From source | `./formfabric worker --data FOLDER ...` (`formfabric.bat worker` on Windows) |
| The installed app | `formfabric worker --data FOLDER ...`, which hands over to its engine and opens no window |
| The frozen engine | `formfabric-engine worker --data FOLDER ...` |

| Option | Meaning |
| --- | --- |
| `--data FOLDER` | needed; the worker's own data folder, made when missing. Never FormFabric's own folder, a folder inside it, or one a window uses |
| `--allow FOLDER` | a folder whose files it may read and where it may write new ones; may be given again |
| `--parent PID` | stop when this process is gone. Default: the program that started the worker; 0 to keep running. Give it always: the installed app may put a process of its own in between |
| `--idle SECONDS` | stop after this long with no call. Default 900; 0 for never |
| `--port N` | the port on 127.0.0.1. Default: any free one. 8380 is refused, because programs look for the window there |
| `--packs FOLDER` | read the body and motion packs from this folder, such as the `packs` folder of the person's FormFabric. Nothing in it is changed. Default: the worker's own, which is empty |

When it is ready it prints one line of JSON to standard output, and writes the same to `worker.json` in its data folder:

```json
{"ready": true, "app": "formfabric", "version": "0.70.0", "url": "http://127.0.0.1:35853", "mcp": "http://127.0.0.1:35853/api/mcp", "port": 35853, "pid": 31466, "data": "/work/fabric", "key_file": "/work/fabric/mcp-agent.key", "agent_folder": "/work/fabric/Agent", "folders": ["/work/job"], "parent": 31456, "idle_seconds": 900}
```

If it cannot start, the line is `{"ready": false, "app": "formfabric", "error": "a sentence for a person"}` and the exit code is 2. Nothing else goes to standard output; the log is in `Logs` in the data folder.

## Using it

Read the key from `key_file` (mode 0600, new at each start) and send it as `Authorization: Bearer` on every request.

| Request | Answer |
| --- | --- |
| `POST` to the address in `mcp` | MCP over HTTP, the same endpoint and tools as the window's ([[Agents-and-MCP]]) |
| `GET /api/mcp/status` | `worker: true`, whether it is enabled, and the folders it may use |
| `GET /api/health` | needs no key: `app`, `version`, `worker: true`, and `busy` while a call runs |
| `POST /api/worker/stop` | stops it |

Without the key, or with an old one, MCP, status and stop answer 401. The window's routes answer 403 (`/api/window/key` 404): a worker gives its window key to nobody.

A drape, as tool calls: `file_open`, `body_remove` for a body in the file, `body_import`, `sim_reset`, `sim_settle`, `export_run`. `sim_settle` and `sim_step` stop after about a minute of work even when the cloth still moves, so repeat `sim_settle` until `settle.settled` is true. `sample_load` drafts a sample on the body instead, which needs a skeleton: a GLB or FBX body with one, not an OBJ. The garment starts empty and is gone when the worker stops, so save or export first.

The whole command catalogue is there except what needs a window. These are not listed, and say why when called: `capture_write`, `anim_play`, `anim_pause`, `cache_frame`, `link_start`, `link_stop`, `formshot_send`, `formshot_stop` and `library_set_roots`. There is no autosave, no crash recovery, no terminal and no model provider in a worker. Its library is its own and starts empty.

A long call such as `sim_settle` holds the engine until it ends; to break it off, stop the worker.

## Stopping it

It stops by itself and removes its key, `worker.json` and lock when:

- it gets `POST /api/worker/stop`;
- it gets SIGTERM (or Ctrl+C);
- the program that started it is gone, which it sees within about two seconds;
- no call came for `--idle` seconds. A call that is still running counts as use. A simulation or a recording left running does not, so ask for `job_state` while it runs.

A call still running gets four seconds, then the worker ends anyway. The data folder stays, with the `Agent` folder and the log in it; the program that made it clears it away, or uses it again for the next worker. Two workers never share one.

## Where it lives

| Path | Holds |
| --- | --- |
| `backend/app/worker_process.py` | the command: options, the ready line, the ways to stop |
| `backend/app/core/worker.py` | what a worker allows, the tools that need a window, the idle clock |
| `backend/app/routers/worker.py` | the stop route, present only in a worker |
| `src-tauri/src/packaged.rs` | the installed app's hand-over |

## Related

[[Agents-and-MCP]] · [[Draping-and-the-Solver]] · [[Animation]] · [[Export-and-UV]] · [[Troubleshooting]]
