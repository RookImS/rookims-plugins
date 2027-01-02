---
name: design
description: Design or change the structure of a project that has, or will have, a boundary-check.toml, including which directories become boundaries, which boundary may use which, contracts, and hidden relations. Use before writing code that needs several boundaries, when adding, splitting, merging, moving or removing a boundary or a relation, and when the structure no longer fits. Trigger phrases include "구조 설계해줘", "경계 나눠줘", "경계 추가해줘", "구조 다시 검토해줘", "design the structure", "split this boundary", "add a contract". For existing code that has no `_interface.toml` files yet, use the adopt skill.
---

<!-- Translation of SKILL.ko.md. If the two differ, SKILL.ko.md wins. Edit SKILL.ko.md first, then retranslate only the changed items here. The frontmatter above lives only in this file. -->

# design

Designs or changes the structure of code under the directory boundary rules. Draft the structure outside the project, check it, show it to the user in a way that lets them compare it with the alternatives, and write only what they approve into the project.

The rules are in `${CLAUDE_SKILL_DIR}/../../docs/directory-boundary-rules.ko.md` (the rules document, in Korean), and all section numbers below refer to that document. This skill covers only which sections to read and which commands to run at each step, plus what the rules document leaves open.

## When this applies

- Dividing a new project or a new feature into several boundaries
- Adding, splitting, merging, moving or removing a boundary
- Setting or changing a relation, a contract or a hidden relation
- Reviewing whether the structure still fits the current features (section 6.3)

To divide existing code that has no interface files yet, start with the adopt skill, `${CLAUDE_SKILL_DIR}/../adopt/SKILL.md`.

Do step 3 only when you divide something into several new boundaries, such as a new project, a new feature, or existing code that is being brought under the rules (section 6.2). Skip it when you change an existing structure (e.g., add a boundary, change a relation). In that case, show in the approval request the other ways of connecting the boundaries that you considered (section 4.1), in place of the table that compares structures.

## 1. See what is already there

1. Read sections 1 to 3, 5.1, 5.2 and 6 of the rules document. To see where the project's programming language conflicts with the rules, read the section '언어별로 다른 점' (how the languages differ) of the language references, `${CLAUDE_SKILL_DIR}/../../docs/languages/README.ko.md`.
2. In a project that is already divided into boundaries, look at the following.
   - `boundary-check diagram`: the current boundaries and relations
   - The structure record (`_structure.toml`): whether some boundary already has the job or the state you are about to assign (section 2.5)
   - `boundary-check check`: the violations that already exist. Look at them first so that you can tell them apart from the ones this design causes

## 2. List the features and the likely changes

- For each likely change, write how often you expect it and why, because the structure is chosen to suit the frequent changes (section 6.2). Look for evidence in what the user said, the project's documents and the git history (e.g., directories that changed together in recent commits), and mark guesses as guesses.
- Ask the user in advance only about unknowns whose answers would change which structure you choose. Decide the rest yourself, and say in the approval request how you decided.
- If it is not settled whether a feature will be built, leave it out of the structure and note it separately.

## 3. Compare several structures

1. Draft several structures as section 6.2 describes and compare them in a table. Put the likely changes in the rows and the structures in the columns, and in each cell list the boundaries you would have to edit for that change in that structure. When several sibling boundaries share a cell, they have to be edited together every time that change comes up. When one boundary appears in several rows, it may be mixing code that changes for different reasons. Weigh both when you choose a structure, and include the table in the approval request as well.
2. Review the structure you chose in the table once more. Using section 6.1, check whether sibling boundaries that always appear together in several rows can be merged, and whether a boundary that never appears alone in any cell has a reason to be separate. It is easy to divide the code too finely by giving every likely change a boundary of its own.

## 4. Make a draft and check it

Until the user approves, do not change the project's interface files or settings (section 5.2). Make the draft in a directory named `boundary-check-draft/` inside a temporary directory, and show the user a draft that has already been checked, so that it does not change again after they approve it. The hooks do nothing inside a directory of that name, so run the checks yourself, following the steps below. If the draft is in a directory with any other name, the hooks tell you to fix the draft's code as well, and they stop the response that asks for approval.

1. Write the settings and the interface files. If there is already code, work in a copy of the project: move the files that belong somewhere else in the new structure, and update the paths that point to them. You do not have to fix the code that breaks the rules under the new structure. In the approval request, you only need to say how much of it there is.
2. If a file does not exist yet, list it under planned (section 2.2). If it is to become an entry point or a contract once it is implemented, say so in its description.
3. Choose how to connect boundaries from section 4.1. Read section 7 when a boundary cannot directly call a function it needs, and section 8 when both sides have to know the same name or format.
4. In the directory that holds the draft, generate the structure record with `boundary-check record --write` and check the draft with `boundary-check check --declarations-only`. If there is code, also run `boundary-check check` to see which code would have to be fixed under this structure.
5. The checker cannot tell you the following from a draft alone, so reread the draft and check each item yourself.

| What to check | Section |
|---|---|
| Whether each boundary meets the criteria for making one and has the right name and place, and whether shared code is in the right place | 6.1 |
| Whether any hidden decision or entry point is missing | 2.2 |
| Whether each relation points the right way and is open only to boundaries that will use it | 3.2 |
| Whether the published and republished files, and their types, give away a hidden decision or let others skip what a boundary does | 3.3, 3.4 |
| Whether each state has an owning boundary, and each library that has to be hidden is listed as private | 3.6 |
| Whether you have settled where tests and special code go, and how files outside every boundary's directory are classified and which boundary they belong to | 3.7, 2.4 |
| Whether a contract is called for, and if so, whether it contains the right things and the right boundary publishes it; and whether any boundary receives a capability it depends on only as an argument, with no contract | 7.1, 7.2 |
| Whether relations that the code does not show are made visible in the right way | 8 |
| Whether anything spans the database tables of several boundaries. If so, settle it with the user | 10 |

## 5. Ask for approval

The user decides from this request alone, without reading the code. Write the following in this order, and leave out any item that does not apply.

1. **What to decide:** In one or two sentences, say what you are asking the user to approve and why you recommend that structure. If there is anything else the user has to decide, put it here too.
2. **The structure:** Draw the directories as a tree, with the role of each boundary and what it hides. Below the tree, write which boundary uses which, the relations that the code does not show, the published files, the owned states and the private libraries. When changing an existing structure, show only what changes, side by side with its current state. In that case, put the relations and promises (section 5.1) that affect other boundaries at the top, and say how much code has to be fixed.
3. **The comparison:** Give the table from step 3, and for each structure you did not choose, state in one sentence what it divides the code by.
4. **What could have been decided differently:** Wherever there was another choice (e.g., how two boundaries are connected, a contract, a hidden relation, which boundary owns a state), say what the option you chose and the ones you did not each gain and give up.
5. **What is assumed or left open:** List the likely changes that are only guesses, the things you decided without asking, and the features you left out of the structure.
6. **The path of the draft:** Give it so that the user can open the interface files if they want to see what is in them.

Where Mermaid is rendered as a diagram (e.g., in a pull request description), include the output of `boundary-check diagram` as well.

## 6. Write it into the project

1. Before you move a published file or stop publishing one, run `boundary-check scope <file>` to learn where to look for code that uses it (section 5.4). Once the file has moved, the command no longer works for its old path.
2. Copy the approved draft into the project as it is, regenerate the structure record with `boundary-check record --write`, and delete the temporary directory that held the draft. Confirm that `boundary-check check` shows nothing new beyond what you told the user when you asked for approval.
3. If it turns out during implementation that something cannot be built with the approved structure, go back to step 5 and get approval again before changing the structure. If it can be built and you have merely found a better structure, follow section 6.3.

## Commands

For details of `boundary-check`, see the section '명령' (Commands) of the plugin README, `${CLAUDE_SKILL_DIR}/../../README.ko.md`. If the command cannot be found, follow the section '검사기 빌드하기' (Building the checker) of that document.
