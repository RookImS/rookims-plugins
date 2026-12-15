<!-- Translation of README.ko.md. If the two differ, README.ko.md wins. Edit README.ko.md first, then retranslate only the changed items here. -->
# relations-check

**English** | [한국어](README.ko.md)

A Claude Code plugin that records, in a relations file, the relations between files that a search cannot find, and when only one side changes, has Claude check the other side.

## What it does
- Reads the relations recorded in the relations file (`docs/relations.json`) and the pairs fixed by the naming rule (translations and explanation documents).
- Right after a file is edited with Edit or Write, tells Claude which files are tied to it. It does not block.
- When Claude is about to end a response, if a file Claude changed in that response has a tied file that did not change with it, it blocks once and says so. Claude reads the tied file and either fixes it or says in the reply why it stays as it is. A relation that has come to point at no file is reported at the same moment, and Claude fixes or removes it.
- The `relations-check:relations` skill tells Claude how to record and change relations and how to handle the warnings. The hook messages point to this skill too.
- Where there is no relations file, it does nothing. Even when installed at user scope, it acts only in projects that keep a relations file.

The relations file is a backstop for misses. Places to fix are found by reading what uses or points to the part being changed, and by searching; this plugin catches what is still missing after that.

## Install
The line below registers the release branch `release` as the marketplace and installs this plugin in one step. Other ways to install, install scopes, updating and removing are in the [repository README](../../README.md).

```
/plugin install relations-check --marketplace RookImS/rookims-plugins#release
```

The hooks and the `relations-check` command run on the shell's `python3` (3.9 or later) and use only the standard library.

## The relations file
It lives at `docs/relations.json`, and the directory that holds `docs/` is the base (root) of the relation paths. The plugin looks for the relations file by walking up from the edited file, so even when the session was opened in another project, the relations of the root the edited file belongs to apply.

| Key | Value |
|---|---|
| `version` | `1` |
| `relations` | The list of relations. See the table below |
| `pair_tags` | Language tags used for name pairs. Example: `["ko"]` |
| `scan` | Where to look for changed files and for files that write out a path (path patterns). Example: `["*.md", "docs/**"]` |
| `ignore` | Path patterns removed from every file list the plugin looks at (files a relation points at, name pairs, `scan`). Example: `["**/__pycache__/**"]` |
| `$comment` | A description. Not checked |

One relation:

| Key | Value |
|---|---|
| `from` | Path pattern of the side that depends |
| `to` | Path pattern of the side depended on |
| `kind` | One of `doc-doc`, `doc-code`, `code-code`. Used only to split the tables of the reading index |
| `why` | What goes wrong on the other side when one side changes. Passed to Claude verbatim, so written in English |
| `from_part`, `to_part` | Optional. Which part of the file (for example, a section name) |

- The direction is for the record; the check looks at both sides. Whichever side changes, the other side gets checked.
- Record only relations a search cannot find. Imports and references that write the path out in text are not recorded (search and the "files that name this path" notice cover them).
- Unknown keys, missing keys and wrong values are all collected and reported as one error.

### Path patterns
- Paths are relative to root. A pattern cannot start with `/` or `~`, or use `..`.
- `*` matches any characters within one path segment (one part between `/`s); `**` spans several segments.
- A trailing `/` means every file under that directory.
- `{name}` captures one segment. The value captured at one end fills the slot of the same name at the other end. Example: `skills/{skill}/SKILL.md` and `skills/{skill}/agent-reference/` tie together only the same skill. A name missing on the other side is treated as `*`.

### Name pairs
`X.md`, `X.<tag>.md` and `X.guide.<tag>.md` (`<tag>` taken from `pair_tags`) are tied to each other without being recorded in the relations file. When the same pair is also recorded as a relation, the relation's `why` is used.

## Reading index
The tables in `docs/REFERENCES.md`, which people skim, are generated from the relations file. Put the two lines below for each kind where its table goes, and `relations-check render --write` replaces what lies between them with a new table. Text outside the two lines stays as people wrote it.

```
<!-- relations:doc-doc -->
<!-- /relations:doc-doc -->
```

The index and the relations file have no per-language versions. To read the relations in another language, ask Claude.

## Hooks
| When | Script | What it does |
|---|---|---|
| When a Bash or PowerShell command starts and when it ends (even in failure) | `scripts/call_start.py`, `scripts/call_end.py` | Leaves the times the command started and ended in the ledger |
| Right after Edit, Write, MultiEdit or NotebookEdit | `scripts/post_edit.py` | Leaves the edited file and its modification time in the ledger, and tells Claude the tied files and the files that write the path out. Once per file per session |
| When a response is about to end | `scripts/stop.py` | Blocks and reports when a file changed in that response has tied files none of which changed, or when a relation has come to point at no file. Removes records past their retention period |

- The state file is `relations-check-state.json` under the hook input's `scratchpad_dir`; without a `scratchpad_dir`, it goes under `relations-check/<session id>/` in the temporary directory. It holds the signatures of the warnings and relations already reported and the names of the records already judged. Only the Stop hook writes it, swapping it in whole. For each file already announced right after an edit, one marker is created under `relations-check-notified/` in the same place, created only if it does not exist yet, so that of hooks running at once only one gives the notice.
- The ledger is a directory every session on this computer shares, at `relations-check/<user>/ledger/` in the temporary directory. The hooks leave a new file for each tool call, so that hooks running at once do not overwrite each other's records. They record when shell commands start and end, and the files edited with Edit or Write with their modification time right after the edit. The Stop hook removes records older than 24 hours.
- Only files this session changed count as changed: files edited with Edit or Write, and files that changed while one of this session's shell commands ran (files relations point at, and the `scan` range). A file's change time is the later of its modification time and its status change time (ctime), so copies and moves that carry the modification time over (`cp -p`, `rsync -a`, `mv`) are caught too. When a file's current modification time equals the one another session recorded right after an Edit or Write, that version is taken as the other session's and left out. Files a subagent changes count here, since the hooks run for every tool call inside it. Files that people or other sessions change outside this session's tool calls do not count. When Claude learns of such a change, it checks it with `relations-check pending` (the `relations-check:relations` skill).
- Judging happens each time a response ends, over this session's records not judged yet. When the hook lets the response through, it marks the records it read as judged; when it blocks, it leaves them, so they are judged again together with the follow-up work. So a tied file changed in an earlier response does not count as changing together with this one, and a record that appears late, after a judgement, is not missed.
- The roots checked are the roots of the edited files, the root of the session project (`CLAUDE_PROJECT_DIR`), and the Claude config directory (`CLAUDE_CONFIG_DIR` or `~/.claude`).
- When Claude is continuing after a block (`stop_hook_active`), the response goes through. A warning already given does not block again until the changed file is edited again, so that a difference left on purpose does not block every response. A relation that points at no file is reported once per session.
- If `python3` is older than 3.9 or a script fails, the hook ends without doing anything, so a broken hook never blocks the work.

## Commands
Use it to run by hand the checks the hooks make, or to check the relations file after editing it and regenerate the reading index. While the plugin is enabled, `relations-check` can be called directly from the shell.

| Command | What it does |
|---|---|
| `relations-check links FILE...` | Shows, for each file, the tied files and the files that write its path out |
| `relations-check pending FILE...` | Treats the FILEs as changed and shows the tied files that did not change with them. Exit status 1 if there are any |
| `relations-check audit [ROOT]` | Checks that every relation points at real files. 1 if there is a problem |
| `relations-check render [ROOT] [--write]` | Regenerates the tables of the reading index. Without `--write`, it only prints the result |

If the relations file does not fit the format, every problem is printed and the command ends with exit status 2.

## Catching misses
- Every notice says that the list holds only recorded relations and name pairs, that the changed names and values should be searched for, and that when a file had to change but such a search does not reach it, its link is recorded in the same change.
- The notice right after an edit also shows the files in the `scan` range that write that path out.
- Misses that do not show in the text, such as a sentence that paraphrases a behaviour, are beyond this plugin. Those are caught by reviews in which several agents read the documents separately.

## Limits
- For a file directly under root, the path is just the file name, so the "files that name this path" notice also picks up text that means another file of the same name. This notice does not block, so filter it when checking.
- State is kept per session. A new session may give again a warning that an earlier session already gave.
- Files a background shell command changes after it started are not caught as changed, since the hooks take such a command as ended as soon as it is launched (confirmed in Claude Code 2.1.311). They are caught if another shell command was running when the file changed.
- Files that another session changes with a shell command, or that a person changes, while one of this session's shell commands runs count as changed by this session, since who changed them cannot be told.
- If another process (for example, a formatter) rewrites a file right after another session's Edit or Write, before that session's hook reads the modification time, the later version is also taken as the other session's.
- Files changed by an MCP tool that writes files are not caught as changed. On Windows, ctime is the creation time, so files moved with `mv` are not caught either.
