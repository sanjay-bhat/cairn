# Security

## Reporting a problem

Report security problems privately through [GitHub's private vulnerability reporting](https://github.com/sanjay-bhat/cairn/security/advisories/new), not in a public issue. You'll get a reply within a week.

Especially relevant to Cairn:

- **Anything that lets code escape its declared permissions.** A program or package that reaches the network, files or JavaScript without declaring `uses Net`, `uses Fs` or `uses Ffi` is a security bug, even if it needs a compiler bug to do it (decision 0005).
- **Dependencies that gain capabilities without approval** (decision 0008).
- Problems in the `cairn` tool itself, such as path traversal when reading files.

## Supported versions

Until v0.1.0, only the latest pre-release gets fixes.
