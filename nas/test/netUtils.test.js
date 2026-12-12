'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { listCandidates, chooseIp, isPrivateLan } = require('../src/netUtils');

const IFACES = {
  'Ethernet':   [{ family: 'IPv4', internal: false, address: '192.168.1.10' }],
  'Ethernet 2': [{ family: 'IPv4', internal: false, address: '192.168.1.20' }],
  'VPN':        [{ family: 'IPv4', internal: false, address: '100.64.0.10' }],
  'Bluetooth':  [{ family: 'IPv4', internal: false, address: '169.254.250.81' }],
  'Loopback':   [{ family: 'IPv4', internal: true,  address: '127.0.0.1' }],
};

test('listCandidates filters out loopback and link-local addresses', () => {
  const ips = listCandidates(IFACES).map(c => c.ip);
  assert.deepEqual(ips, ['192.168.1.10', '192.168.1.20', '100.64.0.10']);
});

test('isPrivateLan recognizes RFC1918 subnets', () => {
  assert.equal(isPrivateLan('192.168.1.20'), true);
  assert.equal(isPrivateLan('10.0.0.5'), true);
  assert.equal(isPrivateLan('172.20.1.1'), true);
  assert.equal(isPrivateLan('100.64.0.10'), false);
});

test('chooseIp prefers active routed IP over first adapter', () => {
  const candidates = listCandidates(IFACES);
  assert.equal(chooseIp({ candidates, routedIp: '192.168.1.20' }), '192.168.1.20');
});

test('chooseIp respects explicit advertiseIp override', () => {
  const candidates = listCandidates(IFACES);
  assert.equal(chooseIp({ candidates, routedIp: '192.168.1.20', override: '192.168.1.10' }), '192.168.1.10');
});

test('chooseIp ignores invalid override', () => {
  const candidates = listCandidates(IFACES);
  assert.equal(chooseIp({ candidates, routedIp: '192.168.1.20', override: 'abc' }), '192.168.1.20');
});

test('chooseIp falls back to private LAN candidate when routed through VPN', () => {
  const candidates = listCandidates(IFACES);
  assert.equal(chooseIp({ candidates, routedIp: '100.64.0.10' }), '192.168.1.10');
});

test('chooseIp returns 127.0.0.1 when no candidates exist', () => {
  assert.equal(chooseIp({ candidates: [], routedIp: null }), '127.0.0.1');
});
