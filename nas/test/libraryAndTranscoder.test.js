'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');

const { hasNonMonotonicDts, isCompatible } = require('../src/transcoder');
const library = require('../src/mediaLibrary');

test('hasNonMonotonicDts: detects backwards DTS (B-pyramid anomaly)', () => {
  const packets = [
    { pts_time: '58.308000', dts_time: 'N/A' },
    { pts_time: '58.475000', dts_time: '58.308000' },
    { pts_time: '58.392000', dts_time: '58.392000' },
    { pts_time: '58.350000', dts_time: '58.350000' },
  ];
  assert.equal(hasNonMonotonicDts(packets), true);
});

test('hasNonMonotonicDts: accepts monotonic DTS', () => {
  const packets = [
    { pts_time: '0.000000', dts_time: 'N/A' },
    { pts_time: '0.083000', dts_time: '0.000000' },
    { pts_time: '0.042000', dts_time: '0.042000' },
    { pts_time: '0.167000', dts_time: '0.083000' },
    { pts_time: '0.125000', dts_time: '0.125000' },
  ];
  assert.equal(hasNonMonotonicDts(packets), false);
});

test('isCompatible: forces transcoding when hasTimestampAnomaly is true', () => {
  const probeData = {
    streams: [
      { codec_type: 'video', codec_name: 'h264' },
      { codec_type: 'audio', codec_name: 'ac3' },
    ],
  };
  assert.equal(isCompatible(probeData, '.mkv'), true);
  assert.equal(isCompatible(probeData, '.mkv', { hasTimestampAnomaly: true }), false);
});

test('mediaLibrary.watch: auto-detects new subfolder and media file without manual rescan', async () => {
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'dlna-watch-test-'));
  try {
    const cfg = {
      server: { rescanIntervalMs: 0 },
      folders: [{ id: 'test1', name: 'Test', path: tmpRoot, enabled: true }],
    };

    await library.scan(cfg);
    assert.equal(library.getDir(tmpRoot).folders.length, 0);

    let updated = false;
    library.watch(cfg, () => { updated = true; });

    // Give chokidar a moment to initialize native FS watcher
    await new Promise(r => setTimeout(r, 400));

    const subDir = path.join(tmpRoot, 'Orville');
    fs.mkdirSync(subDir);
    const mkvFile = path.join(subDir, 'episode01.mkv');
    fs.writeFileSync(mkvFile, Buffer.alloc(1024));

    // Wait for awaitWriteFinish (1500ms) + debounce (250ms) + margin
    const deadline = Date.now() + 6000;
    while (Date.now() < deadline) {
      const rootEntry = library.getDir(tmpRoot);
      const subEntry = library.getDir(subDir);
      if (rootEntry.folders.some(f => f.name === 'Orville') &&
          subEntry.files.some(f => f.name === 'episode01.mkv')) {
        break;
      }
      await new Promise(r => setTimeout(r, 200));
    }

    assert.equal(updated, true, 'watcher callback should have fired');
    assert.ok(
      library.getDir(tmpRoot).folders.some(f => f.name === 'Orville'),
      'parent folder should contain newly added Orville directory'
    );
    assert.ok(
      library.getDir(subDir).files.some(f => f.name === 'episode01.mkv'),
      'new subfolder should contain newly added mkv file'
    );
  } finally {
    library.stopWatch();
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }
});
