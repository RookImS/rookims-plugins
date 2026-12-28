<!-- Translation of README.ko.md. If the two differ, README.ko.md wins. Edit README.ko.md first, then retranslate only the changed items here. -->
# relations-check

**English** | [한국어](README.ko.md)

A Claude Code plugin that lists, in a relations file, the relations between files that a search cannot find, and has Claude check the other side when only one side changes.

## What it does
- Reads the relations recorded in the relations file (`docs/relations.json`) and the pairs fixed by the naming rule (translations and explanation documents).
- Right after a file is edited with Edit or Write, or a shell command ends, tells Claude which files are tied to the changed files. For a new file, also has Claude check whether there is a relation to record. It does not block.
- When Claude is about to end a response, if a file Claude changed in that response has a tied file that did not change with it, it blocks once and says so. Claude reads the tied file and fixes it where needed; when nothing needs fixing, it does not report on it. A relation that has come to point at no file is reported at the same moment, and Claude fixes or removes it.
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
It lives at `docs/relations.json`, and the directory that holds `docs/` is the base (root) of the relation paths. The plugin walks up from the edited file and uses every relations file it finds, so the relations of every root that contains the edited file apply even when the session was opened in another project. To keep more than one relations file in a repository, see "Several relations files".

| Key | Value |
|---|---|
| `version` | `1` |
| `relations` | The list of relations. See the table below |
| `pair_tags` | Language tags used for name pairs. Example: `["ko"]` |
| `scan` | Where to look for changed files and for files that write out their paths (path patterns). Example: `["*.md", "docs/**"]` |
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

- The direction is only a marker for readers; the check looks at both sides. Whichever side changes, the other side gets checked.
- Record only relations a search cannot find. Imports and references that write the path out in text are not recorded (search and the "files that name this path" notice cover them).
- Unknown keys, missing keys and wrong values are all collected and reported as one error.

### Path patterns
- Paths are relative to root. A pattern cannot start with `/` or `~`, or use `..`.
- `*` matches any characters within one path segment (one part between `/`s); `**` spans several segments.
- A trailing `/` means every file under that directory.
- `{name}` captures one segment. The value captured at one end fills the slot of the same name at the other end. Example: `skills/{skill}/SKILL.md` and `skills/{skill}/agent-reference/` tie together only the same skill. A name missing on the other side is treated as `*`.

### Name pairs
`X.md`, `X.<tag>.md` and `X.guide.<tag>.md` (`<tag>` taken from `pair_tags`) are tied to each other without being recorded in the relations file. When the same pair is also recorded as a relation, the relation's `why` is used.

### Several relations files
One repository can keep several relations files. For example, relations that span the whole repository go in the top-level `docs/relations.json`, and those of a single plugin in `plugins/<plugin>/docs/relations.json`.

- **Where to record:** Record a relation in the relations file of the innermost root that contains both of the files it ties.
- **What applies:** Every relations file above a file applies to it. When the same tied file comes up in several relations files, it is reported once, from the innermost of them. `pair_tags`, `scan` and `ignore` apply only to the relations file they are written in.
- **Connected relations files:** When an inner relations file lies in the `scan` range of an outer one, or a relation of the outer one points at it, the two count as connected. For each place the session works in ("Roots checked" under "Hooks"), the hooks watch the nearest relations file and the ones connected to it, looking for files changed by shell commands and for relations that no longer point at any file. So when you split a relations file, make sure the `scan` of the outer one covers the inner one. A copy of the repository outside the `scan` range of the outer one (for example, a git worktree made inside the repository) is not connected, so a session working in that copy does not count files changed in the original repository as its own changes.

## Reading index
The tables in `docs/REFERENCES.md`, which people skim, are generated from the relations file. Put the two lines below for each kind where its table goes, and `relations-check render --write` replaces what lies between them with a new table. Text outside the two lines stays as people wrote it.

```
<!-- relations:doc-doc -->
<!-- /relations:doc-doc -->
```

The index and the relations file have no translations. To read the relations in another language, ask Claude.

## Hooks
| When | Script | What it does | What it gives you |
|---|---|---|---|
| When a Bash or PowerShell command starts | `hooks/call_start.py` | Records the start time and the files that exist at that point | Lets files changed while the command runs count as this session's changes, and shows which of them are new |
| When a Bash or PowerShell command ends (even in failure) | `hooks/call_end.py` | Records the end time and the files changed meanwhile. For a file changed for the first time in this session, tells Claude the tied files and the files that write its path out. For a new file, asks Claude to check whether there is a relation to record | Even when documents are written with shell commands, Claude learns right away, while the work is going on, which places to update together. If another session or a person rewrites such a file before the response ends, this session's change is still not missed |
| Right after Edit, Write, MultiEdit or NotebookEdit | `hooks/post_edit.py` | Records the edited file's path and modification time. For a file edited for the first time in this session, tells Claude the tied files and the files that write its path out. For a new file, asks Claude to check whether there is a relation to record | Claude learns right away, while the work is going on, which places to update together. From what it records, other sessions can tell that the file's current state is not their own change |
| When a response is about to end | `hooks/stop.py` | Blocks and reports when a file changed in that response has tied files none of which changed, or when a relation has come to point at no file | Stops a response from ending without the tied files being checked. Brings out relations that check nothing any more because the files they named are gone, so they get fixed or removed |

- **Changed files:** The hooks look only at files this session changed: files edited with Edit or Write, and files that changed while one of this session's shell commands ran. Files changed by copying or moving (`cp -p`, `mv` and the like) and files a subagent changes count too. Files changed by shell commands are looked for only among the files relations point at and in the `scan` range. Files changed by people or other sessions do not count. When Claude learns of such a change, it checks it with `relations-check pending` (the `relations-check:relations` skill).
- **New files:** A new file is one that has just appeared and either matches a path pattern of a relation or lies in the `scan` range. Often no relation has been recorded for it yet, so naming the tied files is not enough; the hooks also have Claude check whether there is a relation to record. A file that was renamed or moved counts as new as well.
- **What is judged:** Each time a response ends, the hook judges the files changed since the previous response was judged. So a tied file changed in an earlier response does not count as changing together with this one. If another hook that runs when a response ends blocks it and the response goes on, the changes this hook already let through are judged again together with the new ones. Changes made after this hook itself blocks are judged together with the next response.
- **When it does not report again:** If Claude is continuing because this hook blocked, the response goes through, so the same response is not blocked twice. `stop_hook_active` is true after another hook's block as well, so the hook also checks whether it was the one that blocked. A warning already given does not block again until the changed file is edited again, so that a difference left on purpose does not block every response. A relation that points at no file is reported once per session, and the notice right after an edit is given once per file per session.
- **Roots checked:** The files tied to a changed file are looked for in every root above it. Files changed by shell commands and relations that no longer point at any file are looked for in the root nearest to each of these places and in the roots connected to it ("Several relations files"): the edited files, the session project (`CLAUDE_PROJECT_DIR`), the current working directory and the Claude config directory (`CLAUDE_CONFIG_DIR` or `~/.claude`).
- **What it keeps:** The session's state goes under the hook input's `scratchpad_dir` (without one, under `relations-check/<session id>/` in the temporary directory). The records of tool calls go under `relations-check/<user>/ledger/` in the temporary directory, which every session on this computer shares. These records are how files other sessions changed are told apart, and they are removed after 24 hours.
- **Failures:** If `python3` is older than 3.9 or a script fails, the hook ends without doing anything, so a broken hook never blocks the work.

## Commands
Use it to run by hand the checks the hooks make, or to check the relations file after editing it and regenerate the reading index. While the plugin is enabled, `relations-check` can be called directly from the shell.

| Command | What it does |
|---|---|
| `relations-check links FILE...` | Shows, for each file, the tied files and the files that write its path out. When several relations files lie above the file, the output is grouped by root |
| `relations-check pending FILE...` | Treats the FILEs as changed and shows the tied files that did not change with them, grouped by root. Exit status 1 if there are any |
| `relations-check audit [ROOT]` | Checks that every relation in the relations file nearest to ROOT points at real files. Exit status 1 if there is a problem |
| `relations-check render [ROOT] [--write]` | Regenerates the tables of the reading index from the relations file nearest to ROOT. Without `--write`, it only prints the result |

Without ROOT, the search starts from the current working directory. If the relations file does not fit the format, every problem is printed and the command ends with exit status 2.

## Catching misses
- Every notice says that the list holds only recorded relations and name pairs, that the changed names and values should be searched for, and that when a file had to change but such a search does not reach it, its link is recorded in the same change.
- The notice right after an edit also shows the files in the `scan` range that write that path out.
- Misses that do not show up as a file name or value, such as a sentence that paraphrases a behaviour, are beyond this plugin. Those are caught by having several agents read the documents separately and review them.

## Limits
- For a file directly under root, the path is just the file name, so the "files that name this path" notice also picks up text that means another file of the same name. This notice does not block, so filter it when checking.
- State is kept per session. A new session may give again a warning that an earlier session already gave.
- Files a background shell command changes after it started are not caught as changed, since the hooks take such a command as ended as soon as it is launched (confirmed in Claude Code 2.1.311). They are caught if another shell command was running when the file changed.
- Files that another session changes with a shell command, or that a person changes, while one of this session's shell commands runs count as changed by this session, since who changed them cannot be told.
- If another process, such as a formatter, rewrites a file right after another session's Edit or Write, the rewritten content is also taken as the other session's change.
- Files changed by an MCP tool that writes files are not caught as changed. On Windows, moving a file leaves its times unchanged, so files moved with `mv` are not caught either.
