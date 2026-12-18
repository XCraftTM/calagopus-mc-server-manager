# Security

## Reporting a vulnerability

Please do not open a public issue for security problems. Report them privately through
[GitHub's private vulnerability reporting](../../security/advisories/new) of this repository.

Include what you can of:

- the extension version, the panel version and the server software (Paper, Fabric, …)
- which part is affected (panel extension, helper plugin, helper mod)
- the steps to reproduce it, and what an attacker gains

You get an answer as soon as the report has been looked at. Please give a fix time to ship before you
publish details.

## Supported versions

Only the newest release gets security fixes.

## What the extension can reach

- The extension runs inside the panel and acts with the panel's access to a server's files and console.
  Every request is checked against the `mc-manager.*` permissions of the user (and the panel's own file
  permissions where files are read or changed).
- The helper plugin and helper mod listen on a unix socket file (`.mcmanager.sock`) in the server folder.
  They open no network port. The panel reaches the socket through Wings.
- Outgoing requests are listed in the README's FAQ ("Does it send data anywhere?").
