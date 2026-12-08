import assert from 'node:assert/strict';
import test from 'node:test';
import isNumber from 'is-number';

test('accepts a decimal and rejects text', () => {
  assert.equal(isNumber('1.5'), true);
  assert.equal(isNumber('text'), false);
});
