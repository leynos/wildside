# Architecture Decision Record (ADR) 009: Administrator provisioning

## Status

Proposed.

## Date

2026-12-29

## Context and problem statement

The [schema audit](../user-state-schema-audit-3-5-1.md) recorded that profiles
had no login credentials. Roadmap 3.5.2 retained the fixture password in the
database adapter. The HTTP session assigns administrative access after a
successful login as `admin`. Any automatic association with a historical
fixture identifier or display name could grant access to an existing profile.

## Decision

An operator runs `provision-admin` separately from the server. One PostgreSQL
statement inserts a fresh profile and its credential atomically. The
`user_credentials` primary key and username constraint admit only the single
administrator. A concurrent loser rolls back its profile. Login is read-only
and requires the credential and its associated profile. Fixture tests that
need a database login explicitly seed their own credential through the
`login_fixture` support module after seeding the profile in a disposable clone.
The shared template remains empty.

Use RustCrypto `argon2` 0.5.3 for salted Argon2id hashes in Password Hashing
Competition (PHC) format. This keeps passwords out of SQL parameters and
avoids the input truncation of the database extension's bcrypt option.
Provisioning uses the library defaults and operating-system randomness.
Verification accepts that cost profile only. Two blocking verifications per
service can run concurrently. Further requests receive a temporary failure.
The permit stays with a running task even if its caller disconnects.

## Consequences

Deployments must apply the migration, retire old session keys and provision
a new account. No fixture data or privileges transfer. See the
[operator procedure](../users-guide.md#provision-the-administrator). Automatic
credential rotation and additional accounts remain outside this decision.
Changing the accepted hash profile requires a compatibility strategy first.
