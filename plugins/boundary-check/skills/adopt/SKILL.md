---
name: adopt
description: Apply the directory boundary rules of boundary-check to existing code, one boundary at a time, starting with widely shared code. Use when introducing the rules to a project that has no `_interface.toml` files yet, when continuing to apply them, and when deciding what to do about many violations at once. Trigger phrases include "boundary-check 적용해줘", "기존 코드에 경계 규칙 적용해줘", "경계 적용 이어서 해줘", "위반 정리해줘", "adopt boundary-check", "apply the boundary rules to this repo". For new code, or for changing a structure that is already divided into boundaries, use the design skill.
---

<!-- Translation of SKILL.ko.md. If the two differ, SKILL.ko.md wins. Edit SKILL.ko.md first, then retranslate only the changed items here. The frontmatter above lives only in this file. -->

# adopt

Applies the directory boundary rules to existing code. Get the structure approved first, then turn the code into boundaries one at a time, starting with widely shared code, and fix the violations that each new boundary brings to light. Do not change what the product does.

The rules are in `${CLAUDE_SKILL_DIR}/../../docs/directory-boundary-rules.ko.md` (the rules document, in Korean), and all section numbers below refer to that document. Read sections 1 to 5 and 9 before you start. This skill covers only which further sections to read and which commands to run at each step, plus what the rules document leaves open.

## When this applies

- Applying the rules for the first time to a project that has no interface files
- Continuing to apply them. See what is left in `[split_later]` and `[[violations]]` of the settings, and go on from step 4
- Deciding whether to fix violations that have surfaced all at once or to put them on the list. Follow step 5

To settle the structure of new code, or to change a structure that is already divided, use the design skill, `${CLAUDE_SKILL_DIR}/../design/SKILL.md`.

## 1. Write the settings

Until the user approves, do not change the project (section 5.2). Through the end of step 3, work in a copy inside a directory named `boundary-check-draft/` under a temporary directory. The hooks do nothing inside a directory of that name, so run the checks yourself, following the steps below.

1. In the settings, write the top boundary, how to classify files such as tests and code that is not edited by hand, and which boundary the files outside the top boundary belong to (sections 2.4 and 3.7).
2. Generate the structure record with `boundary-check record --write` and run `boundary-check check`. With only one boundary so far, most of the output is places the checker could not judge, not violations. Resolve now whatever can be resolved the way the checker tells you to. If you leave it, it gets mixed up with later output. The rest cannot be checked, so tell the user about it when you ask for approval.
3. Run the project's tests and note the result. Each time you make a boundary, run them again and compare. If there are no tests, or you cannot run them, compare in another way, as section 5.3 describes, and tell the user what you could not confirm.

## 2. Count which code uses which

With only one boundary there are no violations, so nothing shows which code uses which. To find out, duplicate the copy from step 1, turn every directory in the duplicate into a boundary, and count. The duplicate breaks the rules on purpose, so do not keep it. Create it, count, and delete it in a single command.

1. Under the top boundary, put an interface file with only `role` in every directory that holds code other than tests. Every use between directories then appears as a violation.
2. From the output of `boundary-check check --format json`, extract the file that uses (`file`) and the file that is used (the path in `message`), and count the following.
   - **How many directories use each used file:** Files with high counts are the widely shared code.
   - **How many uses go each way between each pair of directories:** A pair with uses in both directions becomes a cycle if you turn the two into boundaries as they are (section 3.5).
3. Some uses do not appear here: those within a single directory, those in code that the checker cannot read, and those that the checker misses (e.g., opening a file by its path). To see what it misses, open the document for the language in the language references, `${CLAUDE_SKILL_DIR}/../../docs/languages/README.ko.md`, and read the section '놓치기 쉬운 사용' (Uses that are easy to miss). To divide code with such uses, look at its imports and paths separately.
4. From the git history, also count which directories changed together in each recent commit. Use these counts as evidence when you list the likely changes in the next step.

## 3. Settle the structure

Follow the design skill, `${CLAUDE_SKILL_DIR}/../design/SKILL.md`, through step 5 to settle the structure and get it approved. Because you are dividing existing code, add the following.

- **Structures to compare:** Include one that turns the current directories into boundaries as they are, so that what is gained by moving files can be weighed against the effort of moving them.
- **Comparison table:** For each structure, also write how many files would move, how many uses would break the rules once the code is divided that way, and how many cycles would have to be removed first. Estimate these from the counts of step 2. Where the counts cannot tell you, as when a structure splits one file among several boundaries, say so.
- **What to get approved:** Also get approval for the settings and for the order in which to make the boundaries. A boundary that uses code still left in the boundary above makes a cycle as soon as it is made, so start with code that many places use and that does not itself use code elsewhere (section 9.1). If there are many boundaries, settle only the published files of the ones you will make first, and get approval for the rest when their turn comes, because the code changes while the earlier ones are being made.

## 4. Make the boundaries one at a time

Bring the approved settings into the project, and in their `[split_later]` table write the plan for dividing the code. List the boundaries you are leaving undivided for now (section 9.1), and also the top boundary if it still contains undivided code. In the plan, give the order in which to make the boundaries and, for each one not made yet, what was approved for it (e.g., its role, the decisions it hides, its relations). The copy of the project is in a temporary directory and may be gone by the next session, so the plan alone must be enough to carry on from. Running `boundary-check usable <file>` before editing a file in a boundary listed under `[split_later]` shows the plan. Do not bring in all the interface files at once. Bring in each one when you make its boundary, and delete the copy of the project after you have made every approved boundary.

Then finish all of the following for one boundary before moving on to the next. When you commit, keep each boundary in its own commit. Before you start on each boundary, save the output of `boundary-check check --format json` so that you can tell what is new.

1. Write the interface file and the relations in the boundary above, and assign the tests that check this boundary to it (section 3.7). If any of this has not been approved yet, get it approved first. Choose which files to publish by the boundary's job and the decisions it hides. If you publish a file only because outside code uses it now, the violation goes away, but nothing is hidden any more.
2. If you moved files, search the whole project for the old paths and module names and fix them (section 5.4). The checker does not report the ones in files that are not code (e.g., deployment settings, CI, the settings of other tools).
3. Run `boundary-check check --format json` again, compare it with the output you saved before you started, and deal with everything new. Fix violations as section 4.1 describes, and do not make them disappear by changing how the settings classify files (section 4.2). If you cannot fix a violation now, settle it in step 5. Deal with the places the checker could not judge as well. Code that still looks up a moved name at its old location falls into this group, not among the violations, and so do published files that expose a type the checker cannot determine.
4. Confirm that the project's tests give the same result as before you made this boundary, and regenerate the structure record with `boundary-check record --write`.
5. Remove the parts you have finished from the plan under `[split_later]`.

If you have to depart from the approved structure, follow step 6 of the design skill.

## 5. Decide what to do with violations you cannot fix now

Listing a violation needs the user's approval (section 9.2). If you ask about violations one at a time, it is hard for the user to see what they are deciding, so group the ones with the same cause and show the following for each group.

- Which code uses what from which boundary, and in how many places
- What would change, and how much, if they were fixed now
- When they would be fixed if listed, and what needs care until then

If there are many to list, also offer the option of not making this boundary yet and postponing it in `[split_later]`. A violation that makes a cycle cannot be listed (section 9.2). Using code still left in the boundary above always makes a cycle too, so make that code a boundary first, or postpone this one.

## When you finish

Tell the user which boundaries you made and which files you moved, which violations you listed, what could not be checked, and which boundary to make next.

## Commands

For details of `boundary-check`, see the section '명령' (Commands) of the plugin README, `${CLAUDE_SKILL_DIR}/../../README.ko.md`. If the command cannot be found, follow the section '검사기 빌드하기' (Building the checker) of that document.
