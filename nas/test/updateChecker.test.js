'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const {
  WEEKLY_INTERVAL_SECS,
  isNewerVersion,
  shouldRunWeeklyCheck,
  hasWiredOrLanLink,
} = require('../src/updateChecker');

test('isNewerVersion compares semver tags properly', () => {
  assert.equal(isNewerVersion('v1.2.0', '1.1.0'), true);
  assert.equal(isNewerVersion('1.1.1', '1.1.0'), true);
  assert.equal(isNewerVersion('v1.1.0', '1.1.0'), false);
  assert.equal(isNewerVersion('1.0.9', '1.1.0'), false);
});

test('shouldRunWeeklyCheck enforces 7-day interval', () => {
  const now = 1_700_700_000;
  assert.equal(shouldRunWeeklyCheck(0, now), true);
  assert.equal(shouldRunWeeklyCheck(now - WEEKLY_INTERVAL_SECS + 60, now), false);
  assert.equal(shouldRunWeeklyCheck(now - WEEKLY_INTERVAL_SECS, now), true);
});

test('hasWiredOrLanLink accepts Ethernet/NAS interfaces and rejects Wi-Fi-only hosts', () => {
  assert.equal(
    hasWiredOrLanLink({
      eth0: [{ family: 'IPv4', internal: false, address: '192.168.1.50' }],
    }),
    true
  );
  assert.equal(
    hasWiredOrLanLink({
      wlan0: [{ family: 'IPv4', internal: false, address: '192.168.1.51' }],
    }),
    false
  );
  assert.equal(
    hasWiredOrLanLink({
      lo: [{ family: 'IPv4', internal: true, address: '127.0.0.1' }],
    }),
    false
  );
});
