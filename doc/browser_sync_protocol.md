# Browser Sync Protocol V1

Status: protocol decision; runtime implementation and browser execution remain
open.

## Scope

This protocol synchronizes a browser projection with a Kogwistar Core event
log. It does not define graph identity, lifecycle, provenance, ACL, event
payloads or transaction semantics. Those remain owned by the Core contracts
and stores.

The protocol applies to one Core event namespace at a time. Core assigns a
strictly increasing, namespace-local sequence to each appended entity event.
The browser consumes those sequences through the existing
`EventReadStore::replay_events`, `replay_cursor` and `latest_event_seq`
contracts.

## Roles

1. **Effect owner** — the authenticated server or native process that owns
   the namespace and decides which writer may append events.
2. **Writer** — the process that currently owns the namespace write lease.
3. **Projection consumer** — the browser worker that materializes a local
   PGlite projection and advances a durable replay cursor.

A browser is never trusted to mint its own write authority. It may receive a
lease from the effect owner, and the effect owner must fence an older lease
before granting a new one.

## Single Writer Invariant

For a namespace, at most one unexpired writer lease may exist.

A write lease contains:

```json
{
  "protocol_version": 1,
  "namespace": "conversation-42",
  "writer_id": "browser-worker-7",
  "epoch": 4,
  "issued_by": "server:conversation-42",
  "authority_digest": "sha256:..."
}
```

The effect owner increments `epoch` whenever writer ownership changes. A write
whose namespace, writer or epoch does not match the current lease is rejected
before it reaches the store. Epoch comparison is what fences a stale browser
worker after a tab crash, reload or lost network connection.

The browser may be a projection-only consumer for a namespace it does not own.
It may become a writer only for an explicitly delegated namespace and only
with a lease issued by the effect owner.

## Message Shapes

### Pull Request

```json
{
  "protocol_version": 1,
  "kind": "sync-pull",
  "namespace": "conversation-42",
  "consumer": "browser-pglite",
  "after_seq": 41,
  "limit": 128
}
```

`after_seq` is exclusive. The response starts at `after_seq + 1` and remains
in ascending namespace-local sequence order.

### Event Batch

```json
{
  "protocol_version": 1,
  "kind": "sync-batch",
  "namespace": "conversation-42",
  "writer_epoch": 4,
  "from_seq": 42,
  "through_seq": 43,
  "events": [
    {
      "seq": 42,
      "event_id": "event-42",
      "entity_kind": "node",
      "entity_id": "node-42",
      "op": "UPSERT",
      "payload": {}
    }
  ]
}
```

The event fields are the serialized Core event contract. The browser does not
translate operation names, lifecycle states, provenance or ACL metadata.

### Cursor Acknowledgement

```json
{
  "protocol_version": 1,
  "kind": "sync-ack",
  "namespace": "conversation-42",
  "consumer": "browser-pglite",
  "through_seq": 43,
  "projection_version": 1
}
```

The acknowledgement is durable only after the event append and projection
update commit in the same local transaction. A browser crash before that
commit rolls back both; a crash after it replays from the previous cursor and
observes the already-applied event as idempotent recovery.

## Cursor Rules

1. A consumer stores `last_seq` per namespace and projection version.
2. The next expected sequence is `last_seq + 1`.
3. A sequence greater than the next expected value is a gap. The consumer
   stops, reports the missing range and pulls again from `last_seq`.
4. A sequence at or below `last_seq` is replay. It is accepted only when the
   event identity and projection outcome are idempotent.
5. A sequence for another namespace is invalid.
6. A batch must be contiguous and ascending. A batch may end before the
   current log tail; it is not a gap.

The existing `EventWatermark` in the browser data runtime implements the gap
detection and replay distinction. The protocol adds lease and checkpoint
semantics around it; it does not replace it.

## Transaction Boundary

For every applied batch, the browser worker performs one Core store
transaction:

1. append or recover the Core entity events;
2. update the corresponding graph projections and vector rows;
3. advance the namespace replay cursor;
4. persist the projection version or checksum used for recovery.

The local PGlite transaction provides atomicity for the browser database.
It does not by itself prove durability across browser storage failure or an
abrupt Worker termination; those require the separate reload and abrupt
termination proofs.

## Write Path

Before a browser writer appends an event:

1. verify the lease namespace, writer id and epoch;
2. verify the requested operation is covered by the delegated capabilities;
3. append the event through the shared Core write contract;
4. update the shared projection in the same Core transaction;
5. include the lease epoch in writer diagnostics, but do not add it to the
   Core event payload unless a reviewed Core contract requires it.

The `DelegationAuthorityV1` contract controls capability attenuation. It is
an execution authority, not an authentication credential. The effect owner
derives it from the parent authority; the browser never expands its own
capability set.

## Failure Handling

### Gap

The consumer keeps its last durable cursor, reports the missing inclusive
range and pulls the missing events again. It does not advance the cursor past
the gap and it does not silently rebuild unless the effect owner requests a
full rebuild.

### Stale Writer

The effect owner rejects the old epoch. The browser discards its write lease,
keeps its projection read-only and pulls the authoritative events. It does not
retry the rejected write under a new lease without a new user-visible
decision.

### Duplicate Event

An event id already present at or below the durable cursor is a replay. The
projection update must be idempotent. A different event body under the same
identity is a contract violation and fails closed.

### Browser Reload

The worker reloads the durable cursor and projection version from PGlite,
then pulls from `last_seq`. A cursor without its matching projection is not a
valid checkpoint and triggers an explicit rebuild.

### Abrupt Worker Termination

An uncommitted PGlite transaction is not a checkpoint. After restart, the
worker resumes from the last committed cursor. Storage durability is reported
separately from SQL transaction atomicity.

### Namespace Transfer

The effect owner grants a new lease with a higher epoch. The new writer may
resume at the authoritative tail. The old writer is fenced before it can
append again.

## Security Boundaries

- The browser never chooses its own principal, ACL truth graph or capability
  expansion.
- A lease is scoped to one namespace and one writer epoch.
- The effect owner authenticates the lease issuer and the delegated
  authority.
- The projection consumer verifies namespace, sequence continuity and event
  identity before applying data.
- Remote transport authentication and browser CORS/CSP policy belong to the
  hosting deployment and are not implied by this protocol.

## Implementation Contract

The next implementation slice must provide:

1. serializable V1 lease, pull, batch and acknowledgement types;
2. a lease guard that rejects a stale epoch before a Core write;
3. a durable projection checkpoint bound to namespace, cursor and projection
   version;
4. native tests for gap, replay, stale epoch and transaction rollback;
5. browser tests that pull the same Core fixture into PGlite, reload and
   compare the projection with the native result.

Until those tests execute, this document is a protocol decision, not a
runtime capability claim.
