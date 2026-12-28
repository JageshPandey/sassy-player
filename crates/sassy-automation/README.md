# Automation

Runs a saved list of player steps, now or at a set time. The player asks the
user to review a plan before it is saved.

An AI helper uses the `automation` tool with an `action` and `args`.

## Example: four channels at once

~~~json
{
  "action": "preview",
  "args": {
    "name": "Morning wall",
    "schedule": {"kind": "manual"},
    "steps": [
      {
        "tool": "capability_call",
        "arguments": {
          "capability": "iptv.search-many",
          "input": {"queries": ["News", "Sports", "Music", "Weather"]}
        },
        "timeoutSeconds": 30
      },
      {
        "tool": "capability_call",
        "arguments": {
          "capability": "wall.open",
          "input": {"streams": {"$step": 0, "path": "/streams"}, "audioIndex": 0}
        }
      },
      {
        "tool": "player_state",
        "arguments": {},
        "when": {"step": 1, "path": "/ok", "equals": true}
      }
    ]
  }
}
~~~

`$step` and `step` point to an earlier step, counted from 0. `path` picks a value
from its result. If a condition is false, the step is skipped.

## When a plan runs

| Kind | Meaning |
| --- | --- |
| `manual` | When the user starts it |
| `once` | At one time (`atMs`) |
| `sleep` | After some seconds |
| `interval` | Again and again, with a pause between runs |
| `episodes` | After a number of episodes |

## Rules

- `list` shows status. `cancel` stops the plan.
- If the player cannot tell whether a step finished, it does not run it again.
- Starting the app at a set time is optional. It does not wake a sleeping computer.
