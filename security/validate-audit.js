/** @file Validate audit exception entries against schema, expiry, and live
 * advisories.
 */
import Ajv from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import { VALIDATOR_ADVISORY_ID, VALIDATOR_MIN_SAFE_VERSION } from './constants.js';
import { isValidatorPatched } from './validator-patch.js';
import { assertNoExpired } from './audit-exception-policy.js';
import {
  collectAdvisories,
  partitionAdvisoriesById,
  reportUnexpectedAdvisories,
  runAuditJson,
} from './audit-utils.js';

/**
 * Load a JSON file using the import attribute supported by the current Node
 * version.
 *
 * Node 18 expects `assert { type: 'json' }` while Node ≥20.6 uses
 * `with { type: 'json' }`.
 *
 * @param {string} relPath Path to the JSON module.
 * @returns {Promise<unknown>} Parsed JSON contents.
 */
async function importJson(relPath) {
  const [major, minor] = process.versions.node.split('.').map(Number);
  const attrKey = major >= 20 && !(major === 20 && minor < 6) ? 'with' : 'assert';
  return (await import(relPath, { [attrKey]: { type: 'json' } })).default;
}

const schema = await importJson('./audit-exceptions.schema.json');
const data = await importJson('./audit-exceptions.json');

const ajv = new Ajv({ allErrors: true });
addFormats(ajv); // enable "date" format validation
const validate = ajv.compile(schema);

/**
 * Validate audit exceptions against the JSON Schema.
 *
 * @param {typeof data} entries Entries to validate.
 * @example
 * assertValidSchema([
 *   {
 *     id: "1",
 *     package: "pkg",
 *     advisory: "ADV-1",
 *     reason: "Justified",
 *     addedAt: "2024-01-01",
 *     expiresAt: "2099-01-01",
 *   },
 * ]);
 */
function assertValidSchema(entries) {
  if (!validate(entries)) {
    console.error('Audit exceptions failed schema validation:', validate.errors);
    process.exit(1);
  }
}

assertValidSchema(data);
assertNoExpired(data);

try {
  const { json: auditJson, status } = await runAuditJson();
  const advisories = collectAdvisories(auditJson);

  if (status !== 0 && advisories.length === 0) {
    throw new Error(`pnpm audit failed without reporting advisories (exit status ${status}).`);
  }
  const { expected, unexpected } = partitionAdvisoriesById(
    advisories,
    data.map((entry) => entry.advisory),
  );

  // Report all missing exceptions before inspecting the installed dependency.
  if (unexpected.length > 0) {
    reportUnexpectedAdvisories(unexpected, 'pnpm audit reported vulnerabilities without exceptions:');
    throw new Error(
      'Unexpected vulnerabilities reported by pnpm audit; review stderr for details.',
    );
  }

  const hasValidatorFinding = expected.some(
    (item) => item.github_advisory_id === VALIDATOR_ADVISORY_ID,
  );
  if (hasValidatorFinding && !isValidatorPatched()) {
    throw new Error(
      `Validator vulnerability ${VALIDATOR_ADVISORY_ID} reported but validator < ${VALIDATOR_MIN_SAFE_VERSION} (or local patch missing).`,
    );
  }

  console.log('Audit exceptions valid and vulnerabilities accounted for');
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
}
