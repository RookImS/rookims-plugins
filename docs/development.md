<!-- Translation of development.ko.md. Edit development.ko.md first, then retranslate only the changed items here. -->
# Development guide

**English** | [한국어](development.ko.md)

A guide for people who change, add and release the plugins in this repository. How to install and use the plugins is in the [repository README](../README.md).

## Branches and versions
| Branch | Use |
|---|---|
| `main` | Development. Changes are tried right away on the machine you develop on |
| `release` | Release. Other machines and other people register this branch |

Releases live on a separate `release` branch so that changes still in progress on `main` do not spread to installed copies.

- Once a change has been tried on `main` without problems, merge it into `release` and raise `version` in the changed plugin's `.claude-plugin/plugin.json`.
- Installed copies get new content only when `version` goes up. If the content changes and `version` stays the same, an update ends with "already at the latest version".
- Write `version` at the first merge into `release`. Without `version`, the git commit is the version, so on `main` every commit becomes a new version.
- Write the version in `plugin.json` only. A `version` on the plugin's entry in `marketplace.json` is ignored at install time, and the check warns when the two differ.

## Trying changes
Register the directory you cloned the repository into as a marketplace. A local directory is read in place rather than copied, so after editing files, `/reload-plugins` in a session picks up the change right away.

```
claude plugin marketplace add <repository path>
claude plugin install relations-check@rookims-plugins
```

- A marketplace name holds one source. Registering the same name with another source makes the name point at the new source, and installed plugins update from it too. To check the released version on the development machine, register `RookImS/rookims-plugins#release` again; to go back to development, register the repository path again.
- To try a plugin for one session without installing it, start with `claude --plugin-dir plugins/<plugin>`. If a plugin of the same name is installed and enabled, only one of the two registers its hooks, so turn off the installed one with `claude plugin disable <plugin>@rookims-plugins`.

## Adding a plugin
One plugin has one purpose. Whether a new feature goes into an existing plugin or into a new one is decided by the criteria below.
- Features that are always enabled and disabled together, that use the same code or data, or whose versions go up together belong in one plugin.
- Hooks run in every session where the plugin is enabled, so a feature with hooks goes into a small plugin of its own.
- The skill descriptions of an enabled plugin enter the context of every session, so skills that are not used together are not gathered into one plugin.

Put a new plugin under `plugins/<name>/`, add an entry to `plugins` in `.claude-plugin/marketplace.json`, and add a row to the "Plugins" table of the repository README (`README.ko.md` and its translation `README.md`). The entry's `name` becomes the install name (`<name>@rookims-plugins`), so keep it equal to the `name` in the plugin's `plugin.json`, and do not change it once released: changing it leaves existing installs unable to load the plugin.

## Document languages
The sources are the Korean documents (`*.ko.md`), in the language of those who write and review them; the file with the same name minus `.ko` is the English translation. The English version is the one GitHub shows by default.

- A comment at the top of each English document names its source. When changing a document, change the Korean version first, then carry only the changed items into the English version in the same piece of work. Leave the wording of the other items as it is.
- For skills, `SKILL.ko.md` is the source and `SKILL.md` its translation. The machine-read frontmatter lives only in `SKILL.md`. `SKILL.guide.ko.md` is a Korean manual and has no translation.
- The relations file and `docs/REFERENCES.md` have no translations.

## Layout
| Path | Holds |
|---|---|
| `.claude-plugin/marketplace.json` | The marketplace name, owner and plugin list |
| `plugins/<plugin>/` | One plugin. How to use it is in its README |
| `docs/relations.json` | The relations between files in this repository. Read by `relations-check` |
| `docs/REFERENCES.md` | An index showing those relations as tables. Generated from `relations.json` |

## Checks
Before merging into `release`, validate the marketplace and the changed plugins, and run the changed plugins' tests.

```
claude plugin validate .
claude plugin validate plugins/<plugin>
```

| Plugin | Tests |
|---|---|
| `relations-check` | Run `python3 -m unittest discover -s tests` in `plugins/relations-check`. Run it with Python 3.9, the lowest supported version, as well to confirm the floor |
