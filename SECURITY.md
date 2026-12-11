# Security

## Reporting a vulnerability

Please don't open a public issue for a security problem. Report it privately through
[GitHub's security advisories](https://github.com/axvilab/navis-rs/security/advisories/new),
or by email to axvi.dev@gmail.com.

Include what is affected, how to reproduce it, and the Navis and Laravel Rust versions. You'll get
an answer within a few days. Once a fix is released, the advisory is published with credit to you,
unless you prefer otherwise.

## Supported versions

Fixes go into the latest 0.x release.

## What Navis does on its own

- Every form is protected by Laravel Rust's CSRF check.
- Pages are served under a strict Content-Security-Policy with a per-request nonce: no inline
  scripts or handlers.
- Every page, record and action is checked against the resource's policy on the server; hidden
  buttons are never the only protection.
- Fields that a form doesn't show for an operation are dropped from the input on the server.
