<!-- Translation of short-rules.ko.md. If the two differ, short-rules.ko.md wins. Edit short-rules.ko.md first, then retranslate only the changed items here. -->

boundary-check: the code in this project follows the directory boundary rules. This is a short version of them for writing code. The full rules are in `{rules}` (in Korean), and numbers in parentheses are sections of that document. Where this version does not settle something, read the section named. Run the commands named below in the project's directory.

## Boundaries (1.1, 2.1-2.4)

- A boundary is a directory with an interface file (`_interface.toml`), or the top directory named by `top` in the settings (`boundary-check.toml`). Other directories only group files.
- A file belongs to the nearest boundary that contains it, or to the one given for it under `[belongs_to]` in the settings.
- A boundary does one job (`role`) and hides how it does it (`hides`). Only files listed in its interface file under `[public]`, `[public.*]` or `[republished]` are public.
- `A -> B` under `[relations]` lets files of A use the public files of B. `A/**` also covers the boundaries below A, and `*` in place of A covers all siblings of B and every boundary below them, except a boundary whose use of B would create a cycle (3.2).

## Before you start (2.5)

- Before editing a file, read the interface file of its boundary and of every boundary above it, except what a hook has already shown you.
- Before you write code that calculates or processes something, or start to use some state (e.g., a DB table, a global object, a file) or an external library, look in the structure record for a boundary that is already responsible for it. Do so when you change a feature as well as when you add one. The record is `_structure.toml` in the top boundary's directory. It lists each boundary's role, and the boundary responsible for each piece of state and each private library. Read it yourself if no hook has shown it to you yet. If a boundary is already responsible, look for what you need in its interface file and code. If the state is not listed, search for its name to see whether some code already handles it.

## Which files a file may use (3)

- Importing or running something in another file counts as using that file. So does merely referring to a type in it, opening it by path, or using a string to look up a name in it. Getting a name through a file that only imports it counts as using the file that defines it.
- A file may use only files in its own boundary, files published by a boundary directly below, and files published by another boundary when the boundary directly above the publishing one has declared a relation that allows it. It may not use code of a boundary above, and may use a file two or more levels below only if the boundaries in between republish it. To see which files of other boundaries FILE may use, run `boundary-check usable FILE`.
- Even in a public file, what the language's conventions mark as private (e.g., Python functions starting with an underscore) is closed to other boundaries. The fact that other code already uses something does not make it allowed.
- The types that a public file exposes in its arguments, return values, exceptions and fields must be specific, and code that uses the file must be allowed to use them too.
- Cycles between boundaries are forbidden without exception.
- Only code of the boundary that lists a piece of state under `[owned_state]` may read or change it directly. A library under `[private_libraries]` may be used only in the boundary that lists it and those below.
- Tests, experimental code and code not edited by hand (e.g., generated code) are treated differently (3.7). Ordinary code may not use tests or experimental code, and tests may not use experimental code either.

## When you may not use the code you need (4)

- Look for a way to connect your file's boundary with the one that has the code, without changing the job of either or exposing what it hides. For example, move code to the boundary whose job it fits, add a function to the other boundary's public file, publish or republish a file, have a boundary above pass in the value, or declare a relation (section 4.1 compares them). If the option you choose needs approval (5), get that first.
- If you cannot find one, stop, tell the user why, and describe the alternatives. Even an urgent fix may not break a rule without approval.
- Do not use a workaround that only hides the problem, such as disguising a dependency on another boundary's code, copying a calculation or a process that another boundary is responsible for, or misclassifying or silently deleting offending code instead of fixing it.

## Approval and reports (5)

- Before changing any of these, stop, give the user the reason and the alternatives, and get approval.
  - Structure: what the interface files specify (e.g., public files, relations), where a boundary is, which boundary an existing file belongs to. Creating or deleting an interface file counts too.
  - Promises: the location, form (e.g., names, arguments, return values) and meaning (what it does, what results or errors it gives) of anything already published. Files under `[public.planned]` (not implemented yet) do not count.
  - Rules: the rules document, and how an existing file is classified (e.g., as a test). Adding an entry under `[[violations]]` in the settings counts too.
- These need only a report when you are done, not approval, even when they change an interface file or the settings. If code that uses something published has to change as a result, get approval first.
  - Adding something new without changing the structure or anything already published (e.g., adding a function to a public file and describing it in the interface file, or, once a planned file is implemented, moving its entry from `[public.planned]` to the list where it belongs).
  - Removing anything already unused before this task, with every boundary left in place. Something used from outside the project or meant for later use, such as an entry point or a file under `[public.planned]`, counts as used.
  - Fixing anything that does not behave as promised.
- Also report what the user needs to know to judge the structure (e.g., a new external library, a violation you came across). Nothing else about the structure has to be reported.
- What the user decided in the request needs neither approval nor a report. The points above still apply to anything else you change to carry it out. If your work would change the product's features, or what the product tells its users, in a way the request did not ask for, ask first (1.2).
- If a change, even one confined to private files, can affect the results of something published, compare those results before and after, with tests where possible. When you change a promise, or move or delete a public file, find what has to change with it, as section 5.4 describes. `boundary-check scope FILE` shows where to look.

## Shared names and formats (8)

- When a name or a format shared by several places (e.g., event fields, settings keys, API endpoints) changes, it has to change in all of them, even if they do not use each other's code. Search the whole project for the name (5.4), and check the other side of each relation under `[hidden_relations]` in the interface files.
- Keep a new shared name or format inside one boundary, or define it as a type or a constant in a public file that every side uses. If neither is possible, follow section 8.

## When you need more

- To create or change boundaries or relations, use the `boundary-check:design` skill. To apply the rules to existing code or reduce the remaining violations, use the `boundary-check:adopt` skill.
