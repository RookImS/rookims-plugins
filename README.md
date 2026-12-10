<!-- Translation of README.ko.md. Edit README.ko.md first, then retranslate only the changed items here. -->
# rookims-plugins

**English** | [한국어](README.ko.md)

A marketplace of Claude Code plugins. Register this repository with Claude Code as a marketplace, and you can pick and install the plugins below.

## Plugins
| Plugin | What it does |
|---|---|
| [`relations-check`](plugins/relations-check/README.md) | Reads the relations between files recorded in a relations file, and when only one side changes, has Claude check the other side |

Each plugin's README covers how to use it and what it needs.

## Install
The line below registers the marketplace and installs the plugin. `#release` makes it fetch the release branch.

```
claude plugin install relations-check --marketplace <owner>/<repo>#release
```

- Inside a Claude Code session, `/plugin install relations-check --marketplace <owner>/<repo>#release` does the same.
- Once the marketplace is registered, refer to a plugin as `<plugin>@rookims-plugins`. For example: `claude plugin install relations-check@rookims-plugins`.
- By default a plugin is enabled in every project (user scope, `~/.claude/settings.json`). To use it in one project only, install it from that project with `--scope project` (`.claude/settings.json`, settings committed to the repository and shared) or `--scope local` (`.claude/settings.local.json`, settings for yourself only).
- If the repository is private, Claude Code fetches it with the installing machine's git credentials (for example `gh auth login`). It cannot fetch through a password prompt.

## Update
Auto-update is off for marketplaces other than the official ones. To get a new version, refresh the marketplace first, then update the plugin. Without the refresh, the plugin update does not see the new version. The update takes effect after Claude Code restarts.

```
claude plugin marketplace update rookims-plugins
claude plugin update relations-check@rookims-plugins
```

You can also turn on auto-update in the marketplace screen of `/plugin`.

## Remove
The first line removes the plugin. To remove the marketplace registration as well, run the second line too.

```
claude plugin uninstall relations-check@rookims-plugins
claude plugin marketplace remove rookims-plugins
```

## Development
How to change or add plugins is in [`docs/development.md`](docs/development.md).
