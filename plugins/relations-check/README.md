<!-- Translation of README.ko.md. If the two differ, README.ko.md wins. Edit README.ko.md first, then retranslate only the changed items here. -->
# relations-check

**English** | [한국어](README.ko.md)

A Claude Code plugin that uses a relations file to record which files to check when a given file changes, and has Claude check them before it ends a response.

## What it does
Most of the places that have to change together turn up in a search for whatever uses or points to the part being changed, so finding them is left to Claude. This plugin takes care of the two kinds of relation that are still easy to miss: those a search does not turn up, and those in which changing one side almost always means changing the other. Recording them keeps Claude from passing over a file because it did not know about the relation, or because it forgot about it while working.

- Reads the relations recorded in the relations file (`docs/relations.json`) and the pairs that follow from file names (translations and explanation documents).
- Right after a file is edited with Edit or Write, or a shell command ends, tells Claude which files to check along with the changed ones. This is only a notice and blocks nothing.
- When Claude is about to end a response with files still left to check, blocks the response and says which files those are. Claude reads them and fixes them where needed. If nothing needed fixing, it does not report on the check.
- Has Claude check whether a new file has a relation to record, and fix or remove a relation that no longer points at any file.
- The `relations-check:relations` skill tells Claude how to record and change relations and how to act on the notices. The notices point to this skill too.
- Where there is no relations file, it does nothing. Even when installed at user scope, it acts only in projects that keep a relations file.

## Install
The line below registers the release branch `release` as the marketplace and installs this plugin in one step. Other ways to install, install scopes, updating and removing are in the [repository README](../../README.md).

```
/plugin install relations-check --marketplace RookImS/rookims-plugins#release
```

The hooks and the `relations-check` command run on the shell's `python3` (3.9 or later) and use only the standard library.

## The relations file
The relations file is `docs/relations.json`. The directory that holds `docs/` is its root, and the paths in the file are relative to that root. The plugin walks up from the edited file and uses every relations file it finds, so the relations of every root that contains the edited file apply even when the session was opened in another project. To keep more than one relations file in a repository, see "Several relations files".

### What to record
Of the relations in which changing one file makes the contents of another wrong, record only these two kinds.

| Kind | Criterion |
|---|---|
| Must-follow relation | A change to one file almost always requires a change to the other, and neither the compiler nor the tests report it when that change is left out |
| Hidden relation | A change to one file can make the other wrong, and a search starting from the changed file does not turn up the other |

Record a relation that meets both criteria as a must-follow relation. Do not record relations that a search turns up and that only sometimes need a matching change. Recording those too adds irrelevant notices, and Claude then starts skipping even the ones that matter.

A relation has a direction. If changing A makes B wrong but changing B leaves A right, record only the relation from A to B.

### Format
Relations are written as lists: under each file, the files to check when that file changes.

```json
"relations": {
  "docs/rules.md": [
    {"check": "docs/checklist.md", "must": true, "why": "Each row restates a rule. A changed rule leaves its row stating the old one."}
  ],
  "src/cli.py": [
    {"check": "README.md", "part": "'Commands'", "why": "The table lists every command. A changed command leaves the table wrong."}
  ]
}
```

| Key | Value |
|---|---|
| `version` | `2` |
| `relations` | Lists like the ones above. A key is the path pattern of the changed file, and the keys of a list item are in the table below |
| `pair_tags` | Language tags used for name pairs. Example: `["ko"]` |
| `scan` | Path patterns that set where the plugin looks for changed files and for files that name a changed file's path. Example: `["*.md", "docs/**"]` |
| `ignore` | Path patterns removed from every file list the plugin looks at (files a relation points at, name pairs, `scan`). Example: `["**/__pycache__/**"]` |
| `$comment` | A description. Not checked |

One item of a list:

| Key | Value |
|---|---|
| `check` | Path pattern of the file to check |
| `why` | What goes wrong in the file to check when the changed file is edited. Passed to Claude verbatim, so write it in English |
| `part` | Optional. The part to look at in the file to check (for example, a section name) |
| `must` | Optional. `true` makes it a must-follow relation; without it, it is a hidden relation |
| `both` | Optional. `true` covers the opposite direction as well: when the file in `check` changes, Claude checks the file written as the key of the list |

- Use `both` when the contents of two files have to agree with each other. When the kind of relation or what goes wrong differs between the two directions, record each direction in the list of the file that changes.
- Unknown keys, missing keys and wrong values are all collected and reported as one error. The same key appearing twice is an error too, because a plain JSON parser would silently drop the earlier list.

### Path patterns
- Paths are relative to the root. A pattern cannot start with `/` or `~`, or use `..`.
- `*` matches any characters within one path segment (one part between `/`s); `**` spans several segments.
- A trailing `/` means every file under that directory.
- `{name}` captures one segment. The value captured at one end fills the slot of the same name at the other end. Example: with `skills/{skill}/SKILL.md` and `skills/{skill}/agent-reference/`, files are tied only within the same skill. A name missing on the other side is treated as `*`.

### Name pairs
The translation pair `X.md` and `X.<tag>.md` and the explanation document `X.guide.<tag>.md` are tied without being recorded in the relations file. `<tag>` is a value from `pair_tags`. When either file of the translation pair changes, Claude checks the other one and the explanation document. The explanation document explains what the pair says, so a change to it does not make the pair wrong; when only the explanation document changes, nothing has to be checked. When the same pair is also recorded as a relation, the relation applies as recorded.

### Several relations files
One repository can keep several relations files. For example, relations that span the whole repository go in the top-level `docs/relations.json`, and those of a single plugin in `plugins/<plugin>/docs/relations.json`.

- **Where to record:** Record a relation in the relations file of the innermost root that contains both of the files it ties.
- **What applies:** Every relations file above a file applies to it. When the same file to check comes up in several relations files, it is reported once, from the innermost of them. `pair_tags`, `scan` and `ignore` apply only to the relations file they are written in.
- **Connected relations files:** When an inner relations file lies in the `scan` range of an outer one, or a relation of the outer one points at it, the two count as connected. For each place the session works in ("Roots checked" under "Hooks"), the hooks watch the nearest relations file and the ones connected to it, looking for files changed by shell commands and for relations that no longer point at any file. So when you split a relations file, make sure the `scan` of the outer one covers the inner one. A copy of the repository outside the `scan` range of the outer one (for example, a git worktree made inside the repository) is not connected, so a session working in that copy does not count files changed in the original repository as its own changes unless one of its shell commands names a path there.

## Reading index
The reading index, `docs/REFERENCES.md`, is for people to skim, and its table is generated from the relations file. Put the two lines below where the table goes, and `relations-check render --write` replaces what lies between them with a new table. Text outside the two lines stays as people wrote it.

```
<!-- relations -->
<!-- /relations -->
```

The index and the relations file have no translations. To read the relations in another language, ask Claude.

## Hooks
| When | Script | What it does | Effect |
|---|---|---|---|
| When a Bash or PowerShell command starts | `hooks/call_start.py` | Records the start time, the files that exist at that point and the roots of the locations that appear in the command | Lets the plugin treat files changed while the command runs as this session's changes, even outside the working directory, and tell which of them are new |
| When a Bash or PowerShell command ends (even in failure) | `hooks/call_end.py` | Records the end time and the files changed meanwhile. For a file changed for the first time in this session, tells Claude the files to check and the files that name its path. For a new file, asks Claude to check whether there is a relation to record | Even when a document is edited with a shell command, Claude learns right away, while it is still working, which places to update along with it. This session's change is still noticed even if another session or a person changes the file again before the response ends |
| Right after Edit, Write, MultiEdit or NotebookEdit | `hooks/post_edit.py` | Records the edited file's path and modification time. For a file edited for the first time in this session, tells Claude the files to check and the files that name its path. For a new file, asks Claude to check whether there is a relation to record | Claude learns right away, while it is still working, which places to update along with the file. From this record, other sessions can tell that the file's current state does not come from a change of their own |
| Right after Read or Grep | `hooks/post_read.py` | Once `hooks/stop.py` (the next row) has blocked a response, records whether Claude read the must-follow file (the file to check in a must-follow relation) | Stops a response from ending while the must-follow file is still unopened |
| When a response is about to end | `hooks/stop.py` | Blocks and reports when a file changed in that response has files to check, or when a relation no longer points at any file | Stops a response from ending with files left unchecked. Points out relations that no longer check anything because the files they named are gone, so that they get fixed or removed |

- **Changed files:** The hooks look only at files this session changed: files edited with Edit or Write, and files that changed while one of this session's shell commands ran. Files changed by copying or moving (`cp -p`, `mv` and the like) and files a subagent changes count too. Files changed by shell commands are looked for only among the files relations point at and in the `scan` range, and only for commands that started after the relations file was created. So the files made by a command that creates a repository (e.g., `git clone`) do not count as changed. Files changed by people or other sessions do not count. When Claude learns of such a change, it checks the file with `relations-check pending`, as the `relations-check:relations` skill tells it to.
- **When it blocks:** For hidden relations and name pairs, the hook blocks only when none of the files to check changed. For must-follow relations it blocks even when the file to check changed too, since an edit to both sides can still leave something out. It also blocks once more if, after that block, Claude tries to end the response without opening the must-follow file. Reading the file with Read or Grep, writing its path in a shell command ("Paths in a command" below), or editing it counts as opening it.
- **New files:** A new file is one that has just appeared and either matches a path pattern of a relation or lies in the `scan` range. Often no relation has been recorded for it yet, so naming the files to check is not enough; the hooks also have Claude check whether there is a relation to record. A file that was renamed or moved counts as new as well.
- **What is judged:** Each time a response ends, the hook judges the files changed since the previous response was judged. So a file to check that changed in an earlier response does not count as changing together with the file changed in this one. If another hook blocks the response as it ends and the response goes on, the changes this hook already let through are judged again together with the new ones. Changes made after this hook itself blocks are judged when the next response ends, but still count as made in the blocked response. If the user interrupts a response, the hook judges nothing at that point, and any changes it has not yet judged count as made in the next response.
- **When it does not report again:** If Claude is continuing because this hook blocked, the response goes through, except for the one further block for must-follow relations. `stop_hook_active` is true after another hook's block as well, so the hook also checks whether it was the one that blocked. A file already reported is not reported again until the changed file is edited again, so that a difference left on purpose does not block every response. A relation that points at no file is reported once per session, and the notice right after an edit is given once per file per session.
- **What the notices say:** When a notice names files to check, it says that the relations file and the name pairs do not cover everything, and has Claude search for the changed names and values too. If Claude finds another file that had to change, it is told to check whether that relation should be recorded.
- **Roots checked:** The files tied to a changed file are looked for in every root above it. Files changed by shell commands and relations that no longer point at any file are looked for in the root nearest to each of these places and in the roots connected to it ("Several relations files"): the edited files (including files that Claude Code reports to the hooks as changed by a shell command), the session project (`CLAUDE_PROJECT_DIR`), the current working directory, the Claude config directory (`CLAUDE_CONFIG_DIR` or `~/.claude`) and the locations that appear in this session's shell commands. Those locations are the directory each command ran in and the paths written in the command; once a location has appeared, it is checked until the session ends. If a root is checked only because it appeared in a command and this session has changed no file there, relations in it that no longer point at any file are not reported.
- **Paths in a command:** The hooks find the paths in a command by reading its text, without running it. Environment variables and variables set in the command with `NAME=value` are replaced with their values. A relative path is resolved against the directory the command ran in and against every directory that appears before the path in the command (e.g., the target of a `cd`). When the hooks check whether the must-follow file was opened, a path that leads to another file does not count, even if the file name is the same. If the text alone does not show which file a path leads to (e.g., because the directory comes from a command substitution), the path counts when the part written in the command matches the end of the must-follow file's path.
- **What it keeps:** The session's state goes under the hook input's `scratchpad_dir` (without one, under `relations-check/<session id>/` in the temporary directory). The records of tool calls go under `relations-check/<user>/ledger/` in the temporary directory, which every session on this computer shares. From these records the hooks tell which files other sessions changed, and the records are removed after 24 hours.
- **Failures:** If `python3` is older than 3.9 or a script fails, the hook ends without doing anything, so a broken hook never blocks the work.

## Commands
Use the `relations-check` command to run the hooks' checks by hand, or to check the relations file after editing it and regenerate the reading index. While the plugin is enabled, it can be called directly from the shell.

| Command | What it does |
|---|---|
| `relations-check links FILE...` | Shows, for each file, the files to check when it changes and the files that name its path. When several relations files lie above the file, the output is grouped by root |
| `relations-check pending FILE...` | Treats the FILEs as changed and shows the files to check before the response ends, grouped by root. Exit status 1 if there are any |
| `relations-check audit [ROOT]` | Checks that every relation in the relations file nearest to ROOT points at real files. Exit status 1 if there is a problem |
| `relations-check render [ROOT] [--write]` | Regenerates the table of the reading index from the relations file nearest to ROOT. Without `--write`, it only prints the result |

Without ROOT, the search starts from the current working directory. If the relations file does not fit the format, every problem is printed and the command ends with exit status 2.

## Limits
- The plugin cannot report a place that is not in the relations file and that a search for names or values does not turn up either (for example, a sentence that paraphrases a behaviour). To find such places, have several agents read the documents separately and review them.
- The plugin can see whether the must-follow file was opened, but not whether it was properly compared with the change.
- For a file directly under the root, the path is just the file name, so the "Files that name this path" notice also picks up text that refers to another file of the same name. This notice does not block, so disregard such files when you check.
- State is kept per session. A new session may report again a file that an earlier session already reported.
- Files that a shell command changes outside the roots checked are not detected as changed. This happens when the path to those files does not appear in the command but is written only inside a script, or is known only once the command runs, such as the result of a command substitution. They are still detected if Claude Code reports them to the hooks as changed. Claude Code can do this from version 2.1.269 onward, and does so in every permission mode when the `bashEditDiffEnabled` setting is on.
- Files that a background shell command changes after it has started are not detected as changed, since to the hooks such a command looks finished as soon as it is launched (confirmed in Claude Code 2.1.311). They are detected if another shell command was running when they changed.
- Files that another session changes with a shell command, or that a person changes, while one of this session's shell commands runs count as changed by this session, since the hooks cannot tell who changed them.
- If another process, such as a formatter, rewrites a file right after another session's Edit or Write, the rewritten content is also taken as the other session's change.
- Files changed by an MCP tool that writes files are not detected as changed. On Windows, moving a file leaves its timestamps unchanged, so files moved with `mv` are not detected either.
