# Security policy

Picket sits between your coding agents and your approval, so we treat security bugs seriously.

## Reporting a vulnerability
**Please don't open a public issue.** Report it privately through GitHub: [Report a vulnerability](https://github.com/openvanguard-dev/Picket/security/advisories/new).

Include what you found, how to reproduce it, and the version (`picket --version`). We aim to reply within 3 working days and to ship a fix, or a plan, within 30 days. We'll credit you in the advisory unless you'd rather not be named.

## Supported versions
Only the latest release gets security fixes while Picket is in 0.x.

## What Picket promises
These are the properties we defend. Breaking any of them is a security bug:
- **Nothing is approved without you.** Only an explicit answer from a person (or a script you run) allows a tool call. Timeouts, errors and crashes fall back to the agent's own prompt.
- **You see what you approve.** Picket shows the exact command or tool input before you can allow it. Pip's bubble only offers one-click approval for a shell command it can show in full; everything else opens in the popover.
- **Only your user can talk to Picket.** The socket is `0600` in a `0700` folder, and both ends check that the other process runs as the same user.
- **Local only.** No network listener, no cloud service and no telemetry. Prompts and commands are held in memory only while they wait.
- **Agent settings are edited carefully.** `picket install` shows a diff, asks first, makes a backup and keeps the file's permissions.

## Out of scope
- Anything that already runs as your user. It can read your files and drive your agents directly, so Picket can't protect against it.
- Approving something harmful yourself. Picket shows you the input but doesn't judge it.
- Builds you made from modified sources.
