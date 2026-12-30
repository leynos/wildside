/** @file Validate the Rust audit ledger on stdin before emitting any arguments. */
import { readFileSync } from 'node:fs';
import { assertNoExpired } from './audit-exception-policy.js';

/**
 * Require a real calendar date before comparing ISO dates lexically.
 * @example isDate('2026-02-29') // false
 */
function isDate(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(value);
  return Number.isFinite(date.getTime()) && date.toISOString().startsWith(value);
}

/**
 * Only fixed-format identifiers may enter the Make recipe's argument vector.
 * @example auditArguments([]) // []
 */
function auditArguments(entries) {
  if (!Array.isArray(entries)) throw new Error('Expected a Rust audit exception array');
  const ids = new Set();
  for (const [index, entry] of entries.entries()) {
    const id = entry?.id;
    if (typeof id !== 'string' || !/^RUSTSEC-\d{4}-\d{4}$/.test(id) || ids.has(id)) {
      throw new Error(`Invalid or duplicate RustSec identifier at index ${index}`);
    }
    for (const field of ['package', 'reason', 'removeWhen']) {
      if (typeof entry[field] !== 'string' || !entry[field].trim()) {
        throw new Error(`${id} requires a non-empty ${field}`);
      }
    }
    if (!isDate(entry.addedAt) || !isDate(entry.expiresAt)) {
      throw new Error(`${id} requires valid addedAt and expiresAt dates`);
    }
    ids.add(id);
  }
  assertNoExpired(entries);
  return [...ids].flatMap((id) => ['--ignore', id]);
}

const ledger = JSON.parse(readFileSync(0, 'utf8'));
console.log(auditArguments(ledger).join(' '));
