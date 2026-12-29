---
name: relations
description: Record and maintain links between files that a search cannot find, in a project's relations file (docs/relations.json), and act on relations-check warnings. Use when a relations-check hook reports that a tied file did not change, that a relation points at no file or that a new file was created, when the user says they edited a file themselves or a file turns out to have changed outside the session, when adding, changing or removing a relation, when renaming, moving or deleting a file the relations file names, when regenerating docs/REFERENCES.md, or when bringing a relations file into a project — trigger phrases: "add a relation", "relations.json", "regenerate REFERENCES.md", "관계 파일", "관계 추가", "관계 파일 만들어줘", "REFERENCES.md 갱신", "직접 고쳤어", "내가 수정했어". Not for links that a search for the path or names already finds, such as imports or paths written out in text.
---

<!-- Translation of SKILL.ko.md. If the two differ, SKILL.ko.md wins. Edit SKILL.ko.md first, then retranslate only the changed items here. The frontmatter above lives only in this file. -->

# relations

Records and maintains the links between files that a search cannot find, in the relations file `docs/relations.json`, and handles relations-check warnings.

## When this applies

- A relations-check hook reports that a file tied to a changed file did not change, that a relation points at no file, or that a new file was created
- You learn of a file that a person or another session changed
- You add, change, or remove a relation
- You rename, move or delete a file the relations file names
- You regenerate `docs/REFERENCES.md`
- You bring a relations file into a project

## On a warning

1. Read each tied file it names. Where this change made something there wrong, fix it in the same piece of work.
2. Where nothing needs fixing, leave it out of your reply. Mention the check only when it led you to change a file or the relations file, or left something for the user to decide.
3. Warnings come only from the relations file and name pairs. Also search for the names and values you changed to find other places.
4. Where a relation no longer meets the two questions in 'Recording a relation', fix or remove it.

## A file changed outside the session

The hooks look only at files this session changed, so they say nothing about files a person or another session changed. When you learn of such a change from the conversation or a tool result, check it yourself. For example, the user says they edited a file, Claude Code reports that a file changed outside, or a file this session did not edit differs from what you read before.

1. Run `relations-check pending <the file>...` to see tied files that did not change with it.
2. Read each one and check whether that change made something there wrong.
3. That change is not this session's work. Unless you were asked to, tell the user and ask before fixing what it made wrong.

## Recording a relation

Look for links to record both when you change a file and when you create one.

- **When you change a file:** If you find a file that had to change too but that neither a search nor the relations file showed, record the link you nearly missed in the same piece of work. Nearly missing it is the surest sign that the link has to be recorded, whether you came across the file while looking for what to fix or while checking a tied file after a warning.
- **When you create a file:** Check whether the new file is tied to any file whose content it follows or that will use it. Most new files have no such link; if there is none, leave the relations file as it is.

Decide by these two questions alone whether to record a link you found.

1. Does changing one side make the other side wrong?
2. Does a search starting from the changed side find the other side? Do not guess: actually search for the changed side's path, its file name, and the names or values inside it.

Record the link when the answer to 1 is yes and to 2 is no. Record nothing else.

The examples below are results of the two questions, not a list of kinds to choose from. Record a link that passes both questions even if it resembles no example, and skip one a search finds even if it resembles an example.

- Recorded:
  - Code implements behaviour a document defines, and nowhere in the code is the document's path.
  - The same default value is written separately in a config file and in a guide.
  - One script reads the JSON keys another script writes, and neither file names the other.
  - The code that checks a template does not contain the template's name as text.
- Not recorded:
  - A module reached by an import. The import statement holds the path, so a search finds it.
  - Code whose comment gives the document's path. A search finds it.
  - A name pair such as `X.md` and `X.ko.md`. The plugin finds those by name.

How to record:

- When more than one directory that contains both files has a relations file, record the link in the relations file of the innermost directory (see "Several relations files" in the plugin README).
- In `why`, write what goes wrong on the other side when one side changes, not that a link exists. The hook passes it to Claude verbatim, so write it in English.
- When only part of a file is involved, name the section or function in `from_part` or `to_part`.
- Keys and path patterns (`{name}`, `*`, `**`, a trailing `/`) follow the section "The relations file" in the plugin README, `${CLAUDE_SKILL_DIR}/../../README.md`.
- Afterwards run `relations-check audit <root>` and confirm 0 problems, and where `<root>/docs/REFERENCES.md` exists, regenerate it with `relations-check render <root> --write`. `<root>` is the directory whose `docs/` holds the relations file you recorded the link in.

## Renaming, moving or deleting a file

- In the same piece of work, fix or remove the relations that use its path in the relations files of the directories above it, and check each relations file you changed with `relations-check audit <root>`.

## Reading index

- The tables in `docs/REFERENCES.md` are generated from the relations file by `relations-check render --write`. Never edit the tables by hand; people write only the text outside them.
- The relations file and the index have no translations.

## Bringing a relations file into a project

- In a project the user owns or leads, when the first relation worth recording appears, copy the template `${CLAUDE_SKILL_DIR}/../../templates/relations.template.json` to `docs/relations.json` and replace its example relation with the real one. Never create it empty.
- Where documents already carry header lists (`Depends on:`/`Referenced by:`, `참조:`/`피참조:`) or a hand-written `docs/REFERENCES.md`, put each link in them through the two questions above and move into the relations file only those a search cannot find.
- Remove the header lists unless the project's instructions require them. For a hand-written index, replace its tables with the table markers (the plugin README, section "Reading index"), regenerate it with `relations-check render --write`, and where the text outside the tables says the index is updated by hand, change it to say it is generated from the relations file.
- In any other project, only propose bringing it in.

## Commands

`relations-check` runs from the shell while the plugin is enabled: `links` (tied files), `pending` (tied files that did not change), `audit` (whether each relation points at real files), `render` (index tables). The section "Commands" in the plugin README has the details.
