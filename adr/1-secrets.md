# Secure secrets

## Context

lk-jwt-service holds various secrets (e.g. the application service tokens) in
memory. These may accidentally be leaked over channels such as logging, for
instance by an innocuous logging of a surrounding type with `{:?}`.

## Decision

We deliberately don't go to lengths to protect secret values while they are
being determined (which may involve reading from a file or trimming strings).
The configuration parsing code that does this is small and confined, so it
may handle secrets as plain strings.

As soon as a secret value has been determined, it is wrapped in `SecretString`
from the [`secrecy`](https://docs.rs/secrecy) crate. This type automatically
redacts its `Debug` output and has no `Display` implementation which prevents
accidental logging.

The wrapped secret value is only unwrapped at the final point of use via the
`expose_secret()` member function. Any usages inbetween pass the secret
around in the `SecretString` wrapper only.

`SecretString` has no `PartialEq` implementation on purpose because that would
breach the `expose_secret()` access model. Within lk-jwt-service, a custom
`PartialEq` implementation for a struct that encloses `SecretString`s may only
be added under `#[cfg(test)]`. The enclosing struct is destructured exhaustively
in these implementations so that we get a build error when a new field in the
struct requires an update of the comparison algorithm.

We chose `secrecy` over a custom type because it is small, widely used and
additionally securely wipes the wrapped value from memory when it is dropped.

## Consequences

- `secrecy` becomes a dependency.
- The protection is by convention. A new secret must be wrapped in `SecretString`
  when being added. Nothing recognizes new secrets automatically.
- Secrets are not protected while the configuration is being parsed. Code
  there must take care not to log them or include them in error messages.
- Wiping secrets from memory is best effort only. The plain strings that a
  secret passes through before being wrapped are not wiped securely.
- Structs that hold wrapped secrets can safely derive `Debug` and be logged
  without leaking.
- Every secret access happens via `expose_secret()`, so the full set can be
  found and audited by tracing the `expose_secret()` usages.
- Accessing secrets gets minimally less ergonomic in code.
- Structs containing secrets cannot be compared outside of tests. Fields have
  to be compared one by one instead.
