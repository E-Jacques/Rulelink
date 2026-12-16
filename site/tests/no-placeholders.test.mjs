import assert from 'node:assert/strict';
import { test } from 'node:test';

import { PLACEHOLDER } from '../src/docs/no-placeholders.mjs';

test('a template left unfilled is a placeholder', () => {
  assert.match('Hello {{ name }}', PLACEHOLDER);
  assert.match('TODO: write this', PLACEHOLDER);
});

test('a GitHub Actions expression is not a placeholder', () => {
  assert.doesNotMatch('RULELINK_TOKEN: ${{ secrets.RULELINK_TOKEN }}', PLACEHOLDER);
});
