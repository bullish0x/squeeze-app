# Security

The Squeeze runs on volunteers' computers, so we take reports seriously.

## Reporting a problem

Please report security problems **privately**, not in a public issue: use **Report a vulnerability** under this
repository's [Security tab](../../security/advisories/new). Only the maintainers see it.

Helpful to include: what you found, the app version (Settings shows it) and system, and steps to reproduce.
We aim to reply within a week, but the Squeeze is run by volunteers, so replies are best effort. Please give us
a reasonable time to fix it before you share details.

## What counts

Anything that lets someone other than you make the app do more than [ON-YOUR-MACHINE.md](ON-YOUR-MACHINE.md)
says, for example:

- the hub, or someone posing as it, getting the app to run code, read your files, reach your local network or
  ask Ollama for anything but a plain chat
- a downloaded program or model running without matching its pin
- a job's input or result being written to disk, shown, or sent anywhere but the hub
- a release file that doesn't match its checksum or build record

Problems in the hub at gpu.tanggang.life are welcome through the same form.

## Supported versions

Only the latest release gets fixes. New releases are announced at gpu.tanggang.life and on the
[Releases](../../releases) page.
