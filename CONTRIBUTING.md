# Contributing

Bug reports and ideas are welcome as [issues](../../issues). Security problems go through
[SECURITY.md](SECURITY.md) instead.

## Reporting a bug

Please include:

- the extension version (Admin → Extensions) and the panel version
- the server software and Minecraft version, and whether the helper plugin or mod is installed
- what you did, what you expected and what happened
- errors from the browser console or the panel log, if there are any

## Code changes

The project is licensed under the GNU General Public License v3.0 (see [LICENSE](LICENSE)). For larger changes,
please open an issue before starting on a pull request so we can align on the approach first. By sending a pull
request you agree that your contribution is licensed under the project's license.

How to build and check the code is described in the README under
[Building](README.md#building). Before you send a change:

- `npx oxlint@1.98.0 --deny-warnings frontend/src`
- `cd plugin && ./gradlew check bundle`
- inside a panel checkout: `cargo clippy -p dev_xcrafttm_mcmanager -- -D warnings` and
  `cargo test -p dev_xcrafttm_mcmanager`

Code, comments and documentation are written in English. Changes that users notice get a line in
`CHANGELOG.md` under "Unreleased".
