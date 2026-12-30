---
name: relations
description: Maintain a project's relations file (docs/relations.json), which lists the files to check when a given file changes, and act on the notices of the relations-check hooks. Use when a relations-check hook names files to check or reports that a relation points at no file or that a new file was created, when the user says they edited a file themselves or a file turns out to have changed outside the session, when adding, changing or removing a relation, when renaming, moving or deleting a file the relations file names, when regenerating docs/REFERENCES.md, or when bringing a relations file into a project — trigger phrases: "add a relation", "relations.json", "regenerate REFERENCES.md", "관계 파일", "관계 추가", "관계 파일 만들어줘", "REFERENCES.md 갱신", "직접 고쳤어", "내가 수정했어". Not for links that a search already finds and that only sometimes need a matching change, such as most imports.
---

<!-- Translation of SKILL.ko.md. If the two differ, SKILL.ko.md wins. Edit SKILL.ko.md first, then retranslate only the changed items here. The frontmatter above lives only in this file. -->

# relations

Maintains the relations file `docs/relations.json`, which lists the files to check when a given file changes, and acts on the notices of the relations-check hooks.

## When this applies

- A relations-check hook gives a notice: there are files to check along with a changed file, a relation points at no file, or a new file was created
- You learn of a file that a person or another session changed
- You add, change, or remove a relation
- You rename, move or delete a file the relations file names
- You regenerate `docs/REFERENCES.md`
- You bring a relations file into a project

## Acting on a notice

1. Read the files the notice names. Where this change made something there wrong, fix it in the same piece of work.
2. For a must-follow relation (marked `has to follow` in the notice), reopen the listed file even if you edited it too. For each thing you changed, find where that file covers it and check that it agrees with the change. When both files are edited together, it is easy to leave out part of the change.
3. Where nothing needs fixing, leave it out of your reply. Mention the check only when it led you to change a file or the relations file, or left something for the user to decide.
4. Notices come only from the relations file and name pairs. Also search for the names and values you changed to find other places.
5. Where a relation no longer meets the criteria in 'Recording a relation', fix or remove it.

## A file changed outside the session

The hooks look only at files this session changed, so they say nothing about files a person or another session changed. When you learn of such a change from the conversation or a tool result, check it yourself. For example, the user says they edited a file, Claude Code reports that a file changed outside, or a file this session did not edit differs from what you read before.

1. Run `relations-check pending <the file>...` to find the files to check.
2. Read each one and check whether that change made something there wrong.
3. That change is not this session's work. Unless you were asked to, tell the user and ask before fixing what it made wrong.

## Recording a relation

Look for relations to record both when you change a file and when you create one.

- **When you change a file:** If you find a file that had to change too but that no notice named, decide in the same piece of work whether to record the relation. Nearly missing the file is the surest sign that the relation has to be recorded.
- **When you create a file:** Check whether the new file should be tied to a file whose content it follows or to a file that will use it. Most new files have no such relation; if there is none, leave the relations file as it is.

Decide whether to record a relation by working through these questions in order.

1. Does changing one side make the other side wrong? Consider each direction separately, and record only the directions in which it does.
2. Does changing one side almost always mean changing the other, and would neither the compiler nor the tests report it if that change were left out? If so, record it as a must-follow relation (`must`).
3. Does a search starting from the changed side turn up the other side? Do not guess: actually search for the changed side's path, its file name, and the names or values inside it. If the other side does not turn up, record the relation as hidden, without `must`.

Do not record a relation that fits neither 2 nor 3. Recording those too adds irrelevant notices, and Claude then starts skipping even the ones that matter. Do not record translations and explanation documents either; the plugin ties them by name.

How to record:

- In the list under the changed file's key, add the file to check. When the contents of the two files have to agree with each other, so that a change to either one calls for checking the other, use `both`.
- When more than one directory that contains both files has a relations file, record the relation in the relations file of the innermost directory (see "Several relations files" in the plugin README).
- In `why`, write what goes wrong in the file to check when the changed file is edited, not just that a relation exists. Whoever gets the notice judges from this text whether the change at hand matters. The hook passes it to Claude verbatim, so write it in English.
- When only part of the file to check is involved, name the section or function in `part`.
- The other keys and path patterns (`{name}`, `*`, `**`, a trailing `/`) follow the section "The relations file" in the plugin README, `${CLAUDE_SKILL_DIR}/../../README.md`.
- Afterwards run `relations-check audit <root>` and confirm 0 problems, and where `<root>/docs/REFERENCES.md` exists, regenerate it with `relations-check render <root> --write`. `<root>` is the directory whose `docs/` holds the relations file you recorded the relation in.

## Renaming, moving or deleting a file

- In the same piece of work, fix or remove the relations that use its path in the relations files of the directories above it, and check each relations file you changed with `relations-check audit <root>`.

## Reading index

- The table in `docs/REFERENCES.md` is generated from the relations file by `relations-check render --write`. Never edit the table by hand; people write only the text outside it.
- The relations file and the index have no translations.

## Bringing a relations file into a project

- In a project the user owns or leads, when the first relation worth recording appears, copy the template `${CLAUDE_SKILL_DIR}/../../templates/relations.template.json` to `docs/relations.json` and replace its example relation with the real one. Never create it empty.
- Where documents already carry header lists (`Depends on:`/`Referenced by:`, `참조:`/`피참조:`) or a hand-written `docs/REFERENCES.md`, move only the relations in them that meet the criteria in 'Recording a relation' into the relations file.
- Remove the header lists unless the project's instructions require them. For a hand-written index, replace its tables with the table markers (the plugin README, section "Reading index"), regenerate it with `relations-check render --write`, and where the text outside the tables says the index is updated by hand, change it to say it is generated from the relations file.
- In any other project, only propose bringing it in.

## Commands

`relations-check` runs from the shell while the plugin is enabled: `links` (files to check when a file changes), `pending` (files to check before the response ends), `audit` (whether each relation points at real files), `render` (the index table). The section "Commands" in the plugin README has the details.
