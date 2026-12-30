# Plugin tool

`sassy-plugin` makes, checks and packs plugins.

| Command | What it does |
| --- | --- |
| `new <id> <folder>` | Start a plugin. Add `--ai` for AI tool support |
| `new-service <id> <folder>` | Start a Windows service plugin |
| `build <folder>` | Build it |
| `check <file>` | Check one plugin file |
| `test <folder>` | Run its tests |
| `pair <one> <two>` | Test two plugins together |
| `package <folder> <output>` | Make the `.sassyplugin` file |

`build`, `test`, `pair` and `package` run code from the project. Use them only on
projects you trust.

A new project points to the SDK in this folder. If you move the tool, set
`SASSY_PLAYER_SDK_PATH` to the `sassy-plugin-sdk` folder.

Samples are in `examples`.
