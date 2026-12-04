---
status: proposed
---

# API key writes and invitation issuance: which locks they take, and how an email send fits around them

The spec `docs/specs/multi-tenant-workspaces.md` (S8a items 13 and 14, §6.2, §7.5, §7.7) asks for two things that need a database design: a key is only stored or revoked while its caller is still allowed to do that, and an invitation email is never sent while the organization lock is held, yet a failed send leaves everything as it was. A first attempt at both failed review three times: a check made before the transaction, an email sent under the lock, and a password reset that took the organization lock and stalled behind that email. This ADR fixes the rules once. It adds no table and no migration, and it changes no contract of ADR 0003.

## Decision

### 1. Key issuance and revocation lock the caller, in a fixed order

`POST /v1/api-keys` and `DELETE /v1/api-keys/{id}` run in one `TenantTx` and take these locks, in this order, before they read anything they decide on:

1. The organization lock (`organizations` row, **`FOR NO KEY UPDATE`**), the same lock the team writes of §7.5 take. It orders the key write against a change to a business unit the key names (an archive, a conversion) and against every other team write. It is `FOR NO KEY UPDATE` and not `FOR UPDATE` because every insert into a table with a foreign key to `organizations` (a reset token, a session at sign-in, an invitation) takes `FOR KEY SHARE` on that row, and `FOR UPDATE` conflicts with it: a reset email would wait for a key or team write although reset issuance takes no organization lock. `FOR NO KEY UPDATE` does not conflict with `FOR KEY SHARE`, and still conflicts with itself, so team and key writes keep their order. Nothing updates a key column of `organizations`. S8a1 changes the lock statement (`LOCK` in `repo/organizations.rs`) for every writer that takes it.
2. The caller's `users` row, `FOR SHARE`.
3. The caller's `sessions` row, `FOR SHARE`.

The transaction then re-reads, after the locks, the caller's status and organization role, the session row (a session that is gone, because a sign-out or the expiry cleanup deleted it, is `401`), the session's expiry (idle and absolute, judged on the injectable clock at that moment), and, for creation, the business unit of the grant. It decides on those rows, writes the key or the revocation, writes the event, and commits. It never decides on the `AuthContext` of the request, whose permissions were read when the request arrived.

Why these two rows are enough. Every write that can end the caller's session or take away `api_keys.manage` updates the caller's `users` row or deletes or updates the caller's `sessions` row: a password reset confirmation, `POST /v1/me/password`, deactivation, demotion, and sign-out. `FOR SHARE` conflicts with the `FOR NO KEY UPDATE` lock that an `UPDATE` takes on those rows, so each competing write either commits first (the key request, after the lock wait, reads the new state and answers `401` or `403`) or waits for the key request to commit. `FOR KEY SHARE` would not conflict with an update that leaves the key columns alone, so it is not used.

Rules that keep this deadlock-free and cheap:

- **One order everywhere:** organization row, then `users` rows, then `sessions` rows, then `api_keys` rows. A team write already takes the organization row before the target's `users` row.
- **The usage timestamp of a key is its own transaction.** `last_used_at` (spec S8a item 11) is written in a short transaction of its own, committed before the handler starts, and never in a transaction that holds or waits for the organization lock. Otherwise a key row held for the timestamp could wait for the organization row while a revocation holds the organization row and waits for the key row.
- **Password reset issuance and confirmation take no organization lock.** They touch `password_reset_tokens`, the user's `users` row, and the user's `sessions` rows, in that order, which agrees with the order above. A slow or stuck team write must never hold up a recovery.
- **The check is a re-read, not a version column.** A caller's authorization is a handful of rows. A condition on a version would need a migration and would add nothing here.
- **The caller's session is the one that authenticated the request.** A key created earlier keeps working after its creator's session ends (spec §5.5): only the creation or revocation request itself needs the live session.

A `DELETE` of a key that is already revoked changes nothing and logs nothing (idempotent). Two concurrent revocations of one key log one `api_key.revoked`: the second sees the row already revoked after it takes the organization lock.

### 2. An invitation email is sent between two transactions, with nothing stored before the send

Creation, replacement, and resend of an invitation run in three steps:

1. **Guard (short transaction).** Under the organization lock, run every guard of the operation: permission, the target and the pending invitation under P16 (§6.2), validation, conflicts. Record the **observed state** of the address: no pending invitation (absence), or the pending invitation's ID and stored `sent_at`. Choose the issuance: for a creation or a replacement a new invitation ID, for a resend the existing ID; a new token; an `issuance_id`, a random UUID that is not the token and not derived from it; and `sent_at`, the injectable clock's time raised to be strictly later than the stored `sent_at` of the invitation, when there is one. The idempotency key of the delivery is `invitation.<id>.<sent_at in microseconds>.<issuance_id>`. The clock cannot make two issuances differ (two overlapping requests read the same stored `sent_at`, and a held clock gives the same time), so the `issuance_id` does. A retry of the provider call of this one send reuses the same key; nothing else does. Commit nothing: roll back. The token, the `issuance_id`, and the choices stay in memory.
2. **Send (no transaction, no lock).** Send the email through `EmailSender`. A failure ends the request: `502 upstream-failed` (`503` when email is not configured). Nothing was written, so the invitations are as they were, and the link of the failed email was never stored, so it does not work.
3. **Write (second transaction).** Take the organization lock again, then re-validate the caller's credential on the rows themselves, under locks, in the order of §1: for a user session, the caller's `users` row and `sessions` row, `FOR SHARE`, and read status, organization role, and the session's expiry and existence again; for an API key, the key's `api_keys` row, `FOR SHARE`, and read whether it is revoked or expired and what grant it holds. Derive the caller's permissions from those rows. The permissions that `AuthContext` captured when the request arrived are never reused after the send: a session that ended, a demotion, a deactivation, or a revoked key during the send makes the write refuse with `401` or `403`. Then run every guard of step 1 again on what is stored now, and compare the observed state of step 1 with the stored state: absence must still be absence, and a pending invitation must still have the same ID and `sent_at`. Any difference answers `409 conflict` and writes nothing. Then write: insert the new invitation and revoke the replaced one (replacement), or update `token_hash`, `sent_at`, and `expires_at` (resend), together with the event, and commit. The response follows the commit.

What this gives, and what it does not:

- No email is ever sent while the organization lock is held, so a slow provider holds up nothing, and a key's request, a team write, and a reset run meanwhile.
- A failed send changes nothing, and the previous link keeps working, because the old row is untouched until step 3.
- The previous link of a replacement or a resend stops working when the commit of step 3 returns, which is before the response.
- **A guard or a credential check that fails in step 3 after a successful send** answers with its error (`401`, `403`, `409`, or `422`) and writes nothing. The recipient holds an email whose link was never stored, so it never works (`400 invalid-token`). This is the only way a dead link reaches a recipient, and it needs a competing write in the window between steps 1 and 3. It is the intended outcome of spec S8a item 14 (c): a privileged invitation that a user session created in that window is never replaced or revoked by the key's request. **That includes P16:** the rule "no email is sent for a key's rejected request" (spec §6.2) holds for a request that a guard rejects in step 1, because step 1 comes before the send. It cannot hold for a request that only the guard of step 3 rejects, because the email was already sent; the spec says so, and item 14 tests this case (c) for the stored state and for the dead link.
- **Overlapping requests for one address, or one invitation:** at most one commits. Creation, replacement, and resend all compare the observed state, so the first to reach step 3 wins and every other gets `409 conflict`. A success response always matches a stored link, and the commit order, not the delivery order, decides which link works. Every request of the group may have delivered an email, each with its own delivery key, so the recipient may hold several emails of which at most one link works.
- **Delivery that is uncertain or interrupted.** (a) The provider times out or the outcome is unknown: the request answers `502`, nothing was written, the previous link still works, and the email may or may not arrive. (b) The process exits, the request is cancelled, or the commit of step 3 fails after the provider accepted the email: nothing is stored, the mailed link never works, and the requester sees an error or a dropped connection. (c) The recipient opens the link after the provider accepted it and before the commit of step 3: `400 invalid-token`, and the same link works once the commit has landed. The recovery is the same in each case: the requester repeats the operation. That is a new issuance with its own token and its own delivery key, so a provider that deduplicates by key cannot swallow it, and a repeated operation on a stored invitation replaces it as usual.
- The password reset email already goes out from a tracked background task after the `202` (spec §7.4) and holds no lock. It keeps doing that.

### 3. Tests

The rules are tested as the spec says (S8a items 13 and 14): the competing write holds a lock in a separate transaction, the test observes the key request waiting for it, and no case sleeps. Items 13 and 14 name the cases. An implementation that checks the caller before the transaction, or that sends mail under the organization lock, fails them. These cases are in addition, and the spec carries them in the same items:

- **Lock mode.** While a transaction holds the organization lock, a password reset request completes its token write and its email is delivered, and a sign-in creates its session. Both fail with `FOR UPDATE`.
- **Overlapping resends with a held clock.** The email provider double deduplicates by key. Two resends of one invitation overlap, the clock does not move, and both sends are in flight before either commits. Both deliver (their keys differ), exactly one commits and the other gets `409`, and the link of the committed token is the link of a delivered email and works.
- **Overlapping creates and replacements.** Two creates for one address: one `201`, one `409`, and the link of the `201` works. The same for a create racing a replacement.
- **Credential or role loss during delivery.** The send is held. In separate runs, the caller's session is ended, the caller is demoted, the caller is deactivated, and the key is revoked. After release, the write is refused (`401` or `403`), nothing is stored, and the email had already been delivered.
- **Link before commit, and failure after acceptance.** A lookup of the mailed token between the provider's acceptance and the commit gets `400 invalid-token`, and the same lookup works after the commit. A failure injected into the second transaction after the provider accepted leaves the stored state as it was, and the same request repeated afterwards succeeds.

## Considered options

- **A staged invitation row** (`pending_send`, promoted after the send). It makes the dead-link window smaller and a crash between send and promotion visible. Rejected: it needs a migration, a new state in every invitation query and in the expiry sweep, and a cleanup of staged rows that never got promoted. The window it closes is the one in which a competing write already made the invitation invalid.
- **Send first, then write, with no guard before the send.** Simpler. Rejected: every request that fails a permission, a conflict, or a validation check would still send an email.
- **Commit, then send, and compensate when the send fails.** Rejected: the old link would stop working before the new one exists, and a crash between the commit and the compensation leaves the invitee with no working link.
- **A transactional outbox for the send.** The right choice when a send must survive a crash and be retried (ADR 0004 uses one for erasure). Rejected here: the response must report `502` for a failed send, and an outbox answers before the send.
- **A version column on the caller's `users` row, compared in the key write.** Rejected: a migration, and a row lock gives the same result with no new column.
- **The organization lock alone for the key write.** Rejected: a password reset or a sign-out does not take it, so it would not order them against the key. Making them take it would put recovery behind team writes, which was the stall found in review.
- **`FOR UPDATE` on the organization row.** Rejected: it conflicts with the `FOR KEY SHARE` that every foreign-key insert takes, so a reset email or a sign-in would wait for a team or key write. `FOR NO KEY UPDATE` orders the writers the same way.
- **A reservation of the issuance before the send** (a stored row or a counter, to make the delivery key unique). Rejected: it is a migration and a new state to clean up. A random `issuance_id` in the key gives uniqueness with nothing stored.
- **`FOR UPDATE` on the caller's rows.** Rejected: it would make two key requests of one caller wait for each other for no reason. `FOR SHARE` is enough, because only writers that change those rows need to be ordered against the key write.

## Consequences

- Every key write takes up to four locks and runs two or three extra single-row reads. Key writes are rare, so the cost is small.
- `FOR SHARE` on the caller's session row means a session activity update of that session waits for a key write in flight. It is a single-row wait of milliseconds.
- Invitation requests make two database round trips around the send, take the organization lock twice, and take the caller's credential rows `FOR SHARE` in the second. The lock is held for milliseconds each time and never during the send.
- The delivery key of an invitation has a fourth part, the `issuance_id`. Spec §7.5 and S8a item 8 name the format and need that part.
- A recipient can, rarely, get an email with a link that never worked. The requester sees the error response. The invitation email says nothing that depends on the link being stored; a person who clicks it gets `400 invalid-token` and asks for a new invitation.
- The next ticket that sends email from a request with a lock held (a password reset, an erasure notice, a candidate link) follows the same shape: guard, release, send, write again.
- S8a1 and S8a3 build to this ADR. S8a2 does not depend on it.
- **Not covered:** a sign-in in flight, which verified the password before a reset confirmation and creates its session after it, leaves a live session that the key check would accept. That race is in `auth/sign_in.rs` on `main`, not in these writes. It is a separate ticket.
