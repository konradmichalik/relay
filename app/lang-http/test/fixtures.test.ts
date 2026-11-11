import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { errorCount, parse } from './helpers.js';

const repo = join(import.meta.dirname, '../../..');
const roots = ['fixtures', 'conformance/cases', 'conformance/cli-cases'];

// Broken on purpose (see their case.toml). relay-core reports errors for
// them; the grammar only has to produce a tree, error nodes are allowed.
const deliberatelyBroken = [
  'conformance/cli-cases/exit-parse-error/requests.http', // request line without URL
  'conformance/cli-cases/parse-lenient/requests.http', // header without colon, unclosed handler
];

const files = roots.flatMap((root) =>
  (readdirSync(join(repo, root), { recursive: true }) as string[])
    .filter((file) => /\.(http|rest)$/.test(file))
    .map((file) => `${root}/${file}`)
    .sort(),
);

describe('fixtures', () => {
  test('the corpus is found', () => {
    expect(files.length).toBeGreaterThan(40);
    for (const file of deliberatelyBroken) expect(existsSync(join(repo, file))).toBe(true);
  });

  test.each(files.filter((file) => !deliberatelyBroken.includes(file)))(
    '%s parses without error nodes',
    (file) => {
      expect(errorCount(parse(readFileSync(join(repo, file), 'utf8')))).toBe(0);
    },
  );

  test.each(deliberatelyBroken)('%s still yields a full tree', (file) => {
    const text = readFileSync(join(repo, file), 'utf8');
    expect(parse(text).length).toBe(text.length);
  });
});
