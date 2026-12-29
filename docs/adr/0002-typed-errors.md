# ADR 0002: Typed errors

Status: accepted (2026-12). Amended by ADR 0048: the kind `Unavailable`.

## Context

All errors were `anyhow` strings. A frontend could not tell "not found" from "invalid
input" from "conflict". A REST server needs 404, 400 and 409; an MCP client benefits from
a machine-readable reason.

## Decision

The core returns `tyr_core::Error { kind: ErrorKind, message: String }`. It is
hand-written with no new dependency, and comes with `bail!(Kind, ...)`, `err!(Kind, ...)`
and a `Context` trait that keeps the kind when adding context. The kinds are `NotFound`,
`Ambiguous`, `InvalidInput`, `NotAllowed`, `Conflict`, `ReadOnly`, `Busy` (another writer
held the write lock past the time limit; added with ADR 0022), `Model`, `Io` and
`Internal`. `ErrorKind` serializes in kebab-case. The binary still uses `anyhow` at its
edges.

## Consequences

- MCP tool errors carry `{"error": {"kind", "message"}}` as structured content.
- The mapping to CLI exit codes and HTTP status codes is one table, in
  `docs/architecture.md`.
- Every new error site must choose a kind; tests check the kinds of typical failures.
