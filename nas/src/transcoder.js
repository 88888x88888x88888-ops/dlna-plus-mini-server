'use strict';

const { execFile } = require('child_process');
const ffmpeg = require('fluent-ffmpeg');
const ffmpegStatic = require('ffmpeg-static');
const ffprobeStatic = require('ffprobe-static');

// На NAS/Docker используем системные ffmpeg/ffprobe (FFMPEG_PATH / FFPROBE_PATH),
// иначе — бинарники из npm-пакетов.
const ffmpegBin  = process.env.FFMPEG_PATH  || ffmpegStatic;
const ffprobeBin = process.env.FFPROBE_PATH || ffprobeStatic.path;
if (ffmpegBin)  ffmpeg.setFfmpegPath(ffmpegBin);
if (ffprobeBin) ffmpeg.setFfprobePath(ffprobeBin);

// Codec profiles supported natively by most TVs (Panasonic Viera, Samsung, LG, Sony)
const TV_COMPATIBLE = {
  videoCodecs: ['h264', 'hevc', 'mpeg4', 'mpeg2video', 'mjpeg'],
  audioCodecs: ['aac', 'mp3', 'ac3', 'eac3', 'pcm_s16le', 'pcm_s16be', 'flac'],
  containers: ['.mp4', '.m4v', '.mov', '.mkv', '.avi', '.mpg', '.mpeg', '.vob', '.ts', '.m2ts', '.mts', '.webm'],
};

/**
 * Returns true if packet DTS values go backwards (e.g. B-pyramid reorder depth
 * exceeds SPS max_num_reorder_frames in MKV, causing TV hardware decoders to jump frames).
 */
function hasNonMonotonicDts(packets) {
  let prevDts = -Infinity;
  for (const pkt of packets || []) {
    const dts = parseFloat(pkt.dts_time);
    if (!Number.isFinite(dts)) continue;
    if (dts < prevDts - 0.001) return true;
    prevDts = dts;
  }
  return false;
}

/**
 * Fast ffprobe packet check (~50ms) for streams with B-frames to detect
 * non-monotonic DTS / B-pyramid anomalies that cause slideshow playback on TVs.
 */
function detectTimestampAnomaly(filePath, probeData) {
  return new Promise((resolve) => {
    const vs = (probeData?.streams || []).find(s => s.codec_type === 'video');
    if (!vs || !vs.has_b_frames || !['h264', 'hevc'].includes(vs.codec_name)) {
      return resolve(false);
    }
    if (!ffprobeBin) return resolve(false);

    const duration = parseFloat(probeData?.format?.duration) || 0;
    const offset = duration > 15 ? Math.min(60, Math.floor(duration / 2)) : 0;

    execFile(
      ffprobeBin,
      [
        '-v', 'error',
        '-select_streams', 'v:0',
        '-show_entries', 'packet=pts_time,dts_time',
        '-read_intervals', `${offset}%+#24`,
        '-of', 'json',
        filePath,
      ],
      { timeout: 5000, maxBuffer: 1024 * 1024 },
      (err, stdout) => {
        if (err || !stdout) return resolve(false);
        try {
          const parsed = JSON.parse(stdout);
          resolve(hasNonMonotonicDts(parsed.packets));
        } catch (_) {
          resolve(false);
        }
      }
    );
  });
}

/**
 * Returns true if the file can be played natively without transcoding.
 */
function isCompatible(probeData, ext, options = {}) {
  if (options.hasTimestampAnomaly) {
    return false;
  }
  if (ext && !TV_COMPATIBLE.containers.includes(ext.toLowerCase())) {
    return false;
  }
  const vs = (probeData.streams || []).find(s => s.codec_type === 'video');
  const as = (probeData.streams || []).find(s => s.codec_type === 'audio');

  if (vs && !TV_COMPATIBLE.videoCodecs.includes(vs.codec_name)) return false;
  if (as && !TV_COMPATIBLE.audioCodecs.includes(as.codec_name)) return false;
  return true;
}

/**
 * Probe file metadata (async).
 */
function probe(filePath) {
  return new Promise((resolve, reject) => {
    ffmpeg.ffprobe(filePath, (err, data) => {
      if (err) reject(err);
      else resolve(data);
    });
  });
}

/**
 * Transcode file to TV-compatible stream (MPEG-TS container).
 * Panasonic Viera and other DLNA TVs support live MPEG-TS streams natively.
 */
function createTranscodeStream(filePath, cfg, outputStream, probeData, seekSeconds = 0, options = {}) {
  const tc = cfg.transcoding || {};
  const videoCRF = tc.crf || 23;
  const videoW = tc.maxWidth || 1920;
  const videoH = tc.maxHeight || 1080;

  const vs = (probeData?.streams || []).find(s => s.codec_type === 'video');

  // Копируем видео без перекодирования только когда ТВ его точно потянет:
  //  • H.264 8-бит в пределах maxWidth/maxHeight, • MPEG-2,
  //  • HEVC — по умолчанию (ТВ с 4K); отключить: transcoding.copyHevc = false.
  //  • При аномалии таймстампов (B-pyramid) — обязательно перекодируем.
  const is8bit = !vs || !vs.pix_fmt || !/10|12|16/.test(vs.pix_fmt);
  const withinLimit = vs && (vs.width || 0) <= videoW && (vs.height || 0) <= videoH;
  const canCopyVideo = !options.forceReencodeVideo && !!vs && (
    (vs.codec_name === 'h264' && is8bit && withinLimit) ||
    vs.codec_name === 'mpeg2video' ||
    (vs.codec_name === 'hevc' && tc.copyHevc !== false)
  );

  const inputOptions = ['-threads', '0'];
  if (seekSeconds > 0) {
    inputOptions.unshift('-ss', String(seekSeconds));
  }

  const cmd = ffmpeg(filePath)
    .inputOptions(inputOptions);

  if (canCopyVideo) {
    cmd.videoCodec('copy');
  } else {
    cmd.videoCodec('libx264')
      .outputOptions([
        '-preset ' + (tc.preset || 'veryfast'),
        '-crf ' + videoCRF,
        '-pix_fmt yuv420p',   // 10-bit/HDR → 8-bit, иначе ТВ не декодирует High10
        `-vf scale='min(${videoW},iw)':'min(${videoH},ih)':force_original_aspect_ratio=decrease`,
      ]);
  }
  cmd.outputOptions(['-map 0:v:0', '-map 0:a:0?', '-sn']);
  if (seekSeconds > 0) cmd.outputOptions(['-avoid_negative_ts make_zero']);

  cmd.audioCodec('ac3')
    .audioBitrate('192k')
    .outputOptions([
      '-f mpegts',
      '-flush_packets 1',                  // отдаём данные сразу — быстрый старт воспроизведения
      '-mpegts_flags +resend_headers',     // повторять PAT/PMT — ТВ быстрее подхватывает поток
      '-max_muxing_queue_size 1024',
    ])
    .on('start', (c) => console.log('[transcode] start:', c.slice(0, 140)))
    .on('error', (err) => {
      if (!err.message.includes('SIGKILL') && !err.message.includes('pipe') && !err.message.includes('Output stream closed')) {
        console.error('[transcode] error:', err.message);
      }
    })
    .on('end', () => console.log('[transcode] done'));

  cmd.pipe(outputStream, { end: true });
  return cmd;
}

module.exports = {
  probe,
  isCompatible,
  createTranscodeStream,
  hasNonMonotonicDts,
  detectTimestampAnomaly,
  TV_COMPATIBLE,
};
