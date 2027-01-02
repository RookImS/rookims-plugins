<!-- Translation of development.ko.md. If the two differ, development.ko.md wins. Edit development.ko.md first, then retranslate only the changed items here. -->
# Development guide

**English** | [한국어](development.ko.md)

A guide for people who change, add and release the plugins in this repository. How to install and use the plugins is in the [repository README](../README.md).

## Branches and versions
| Branch | Use |
|---|---|
| `main` | Development. Changes are tried right away on the machine you develop on |
| `release` | Release. Other machines and other people register this branch |
| Working branch | One change. Cut from `main` and brought into `main` through a pull request |

Releases live on a separate `release` branch so that changes still in progress on `main` do not spread to installed copies.

- Once a change has been tried on `main` without problems, merge it into `release` and raise `version` in the changed plugin's `.claude-plugin/plugin.json`. How far to raise it follows from the types of the commits that touch that plugin ("Commit messages"): the major version if there is an incompatible change, the minor version if there is a `feat`, and the patch version otherwise.
- Installed copies get new content only when `version` goes up. If the content changes and `version` stays the same, an update ends with "already at the latest version".
- Write `version` at the first merge into `release`. Without `version`, the git commit is the version, so on `main` every commit becomes a new version.
- Write the version in `plugin.json` only. A `version` on the plugin's entry in `marketplace.json` is ignored at install time, and the check warns when the two differ.

## Getting a change in
Do not commit directly to `main` or `release`. Make a change on a working branch cut from `main`, and bring it into `main` through a pull request.

- One pull request holds one unit of work. Its commits are the steps of that work: each can be reverted on its own and passes 'Checks' on its own. A fix made in answer to review is a new commit, not an amended one.
- Write the pull request title in English, in the commit title format ('Commit messages'), and the description mainly in Korean, though English is also accepted. In the description give the background, what changes and why, where reviewers should look and how it was verified. Mention something the branch leaves out only when a reviewer would look for it there, and leave out follow-up plans the branch does not touch and context that someone reading only this repository cannot know.
- Open a pull request as a draft, and mark it ready for review once you want it reviewed. Claude then reviews it once. The [review instructions](../REVIEW.md) set out the criteria, and the [repository administration guide](repository-admin.md) explains how to use and set up the reviews.
- Merge by rebase when the branch has one commit and by squash when it has several. The squash commit's title is the pull request title followed by `(#number)`, and its body follows 'Commit messages'.
- Merging `main` into `release` is a release, so it follows 'Branches and versions'.
- A change on a working branch can be tried at once through the local registration in 'Trying changes'; a local directory serves the branch currently checked out.

## Commit messages
Commit titles follow the Conventional Commits form `type(scope): description`. The title alone shows what changed and where, and it is what decides how far to raise the version when merging into `release`. Messages are written in English.

| Type | Use |
|---|---|
| `feat` | A new feature or behaviour users will notice |
| `fix` | Corrects wrong behaviour |
| `docs` | Only documents or comments change |
| `refactor` | Changes structure while keeping behaviour |
| `test` | Only tests change |
| `chore` | Other upkeep: settings, license, metadata and the like |

The scope narrows down where the change applies.

- For a change inside one plugin, use the plugin's name. Example: `fix(relations-check): …`
- When it touches only one component of that plugin, add `/` and the component after the plugin's name. Name the component by the unit people using the plugin tell apart: `hooks` for hooks, `cli` for the command-line tool, `templates` for templates, and the skill's own name for a skill. Examples: `feat(relations-check/hooks): …`, `fix(relations-check/cli): …`
- When it spans several plugins or the whole repository (the marketplace list, repository documents, the license), leave the scope out. Examples: `docs: …`, `chore: …`

Descriptions and bodies follow these points.

- Write the description in the imperative, starting in lowercase, without a final period. Keep the whole title within 72 characters.
- Put the body after one blank line following the title. Say why first, then what changed, and wrap lines within 72 characters.
- Leave out context that someone reading only this repository cannot know, such as a conversation or the name of work in another repository.
- For an incompatible change, add `!` right before the title's `:` (for example `feat(relations-check)!: …` or `feat!: …`) and state at the end of the body, under `BREAKING CHANGE:`, what breaks.

## Trying changes
Register the directory you cloned the repository into as a marketplace. A local directory is read in place rather than copied, so after editing files, `/reload-plugins` in a session picks up the change right away.

```
claude plugin marketplace add <repository path>
claude plugin install relations-check@rookims-plugins
```

- A marketplace name holds one source. Registering the same name with another source makes the name point at the new source, and installed plugins update from it too. To check the released version on the development machine, register `RookImS/rookims-plugins#release` again; to go back to development, register the repository path again.
- To try a plugin for one session without installing it, start with `claude --plugin-dir plugins/<plugin>`. If a plugin of the same name is installed and enabled, only one of the two registers its hooks, so turn off the installed one with `claude plugin disable <plugin>@rookims-plugins`.
- If you switch to a branch where hook scripts have moved, the session's hooks keep calling the old paths until you run `/reload-plugins`, and shell commands are blocked.

## Adding a plugin
One plugin has one purpose. Whether a new feature goes into an existing plugin or into a new one is decided by the criteria below.
- Features that are always enabled and disabled together, that use the same code or data, or whose versions go up together belong in one plugin.
- Hooks run in every session where the plugin is enabled, so a feature with hooks goes into a small plugin of its own.
- The skill descriptions of an enabled plugin enter the context window of every session, so skills that are not used together are not gathered into one plugin.

Put a new plugin under `plugins/<name>/`, add an entry to `plugins` in `.claude-plugin/marketplace.json`, and add a row to the "Plugins" table of the repository README (`README.ko.md` and its translation `README.md`). The entry's `name` becomes the install name (`<name>@rookims-plugins`), so keep it equal to the `name` in the plugin's `plugin.json`, and do not change it once released: changing it leaves existing installs unable to load the plugin. Give the plugin's README the one line that installs it (`/plugin install <plugin> --marketplace RookImS/rookims-plugins#release`). It repeats the repository README, but `claude plugin validate` looks for that line and warns when it is missing.

## Document languages
The sources are the Korean documents (`*.ko.md`), in the language of those who write and review them; the file with the same name minus `.ko` is the English translation. The English version is the one GitHub shows by default.

- A comment at the top of each English document names its source, and where the two differ the Korean version wins. When changing a document, change the Korean version first, then retranslate only the changed items in the English version in the same piece of work. Leave the wording of the other items as it is.
- For skills, `SKILL.ko.md` is the source and `SKILL.md` its translation. The machine-read frontmatter lives only in `SKILL.md`. `SKILL.guide.ko.md` is a Korean explanation document and has no translation.
- The relations file and `docs/REFERENCES.md` have no translations.

## Layout
| Path | Holds |
|---|---|
| `.claude-plugin/marketplace.json` | The marketplace name, owner and plugin list |
| `plugins/<plugin>/` | One plugin. How to use it is in its README |
| `REVIEW.md` | The instructions Claude follows when it reviews a pull request |
| `.github/` | The Claude review workflow and the Dependabot configuration. The [repository administration guide](repository-admin.md) explains how to maintain them |
| `docs/relations.json` | The relations between files that are not both inside one plugin. Read by `relations-check` |
| `docs/REFERENCES.md` | An index showing those relations as a table. Generated from `docs/relations.json` |
| `plugins/<plugin>/docs/relations.json` | The relations between files inside that plugin |

Where a relation is recorded depends on how far it reaches. If the two files it ties together are inside one plugin, it goes in that plugin's relations file; every other relation goes in `docs/relations.json`. This way, anyone changing a plugin usually needs to read only that plugin's relations, and when a plugin is moved or deleted, its relations go with it. `relations-check` reads the relations file in every directory above a changed file, so dividing the relations does not cause any to be missed.

Each plugin decides its own internal layout, except that hook entry points (the scripts `hooks.json` runs) go in the plugin's `hooks/`, beside `hooks.json`. The hook configuration and the files that run as hooks then sit in one place, so the directory alone shows which files run as hooks.

## Checks
Before merging into `release`, validate the marketplace and the changed plugins, type-check the Python code, check the changed Rust code, and run the changed plugins' tests.

```
claude plugin validate .
claude plugin validate plugins/<plugin>
pyright
```

- Type-check from the repository root with `pyright`; its settings in `pyrightconfig.json` use the strictest level, `strict`. A hook that fails does nothing and ends without blocking work, so a type error rarely shows while the plugin is in use; this check catches it before anything runs. `pyright` is an npm package: install it with `npm install -g pyright`.
- pyright does not find Python files without an extension on its own (such as the command-line tool under `bin/`). When you add one, list its path under `include` in `pyrightconfig.json`.
- Check Rust code with `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` in the directory that holds its `Cargo.toml`. The enabled lints are listed under `[lints]` in `Cargo.toml`. Install Rust with [rustup](https://rustup.rs).

| Plugin | Tests |
|---|---|
| `relations-check` | Run `python3 -m unittest discover -s tests` in `plugins/relations-check`. Run it with Python 3.9, the lowest supported version, as well to confirm the floor |
| `boundary-check` | Run `cargo test` in `plugins/boundary-check/checker`. If you changed an interface file (`_interface.toml`), first regenerate the structure record (`_structure.toml`) with `cargo run -- --project .. record --write`. To check the hooks and the `boundary-check` command, build the checker in the same directory with `cargo build --release`, then run `python3 -m unittest discover -s hooks` and `python3 -m unittest discover -s tests` in `plugins/boundary-check`. Also run both with Python 3.9, the lowest supported version, to confirm the floor. You must also check the plugin, item by item, against its rules and criteria documents; the [plugin's development guide](../plugins/boundary-check/docs/development.ko.md) (in Korean) explains how |
