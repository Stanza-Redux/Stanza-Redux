// SPDX-License-Identifier: CC-BY-SA-4.0
// Each spread accounts for an equal share of its spine item's uncompressed bytes.
// Samples belong to this book and reading session, independent of the current layout.
function createBookProgress(chapters, now = Date.now) {
 // A starting heuristic for uncompressed XHTML (text plus markup). Images,
 // stylesheets and fonts are separate entries and do not enter the estimate.
 const initialBytesPerMinute = 1800;
 const known = chapters.map(c => c.bytes).filter(bytes => Number.isFinite(bytes) && bytes > 0);
 const typicalChapter = known.length ? known.reduce((sum, bytes) => sum + bytes, 0) / known.length : 1;
 const weights = chapters.map(c => Number.isFinite(c.bytes) ? Math.max(1,c.bytes) : typicalChapter);
 const starts = [0];
 for (const weight of weights) starts.push(starts[starts.length-1] + weight);
 const total = starts[starts.length-1];
 const samples = [];
 let since = null;
 function advance(chapter, pages) {
  if (since === null) return;
  const seconds = (now() - since) / 1000;
  since = null;
  if (seconds < 4 || seconds > 180) return;
  samples.push({seconds, bytes:weights[chapter] / pages});
  if (samples.length > 12) samples.shift();
 }
 function estimate(chapter, page, pages, progress) {
  const last = chapter === weights.length-1 && (progress === undefined ? page === pages-1 : progress >= 1);
  const read = last ? total : starts[chapter] + weights[chapter] * (progress ?? page / pages);
  const fraction = read / total;
  if (last) return {fraction, minutes:0};
  const remaining = total-read;
  const initialMinutes = known.length ? Math.max(1, Math.ceil(remaining / initialBytesPerMinute)) : null;
  if (!samples.length) return {fraction, minutes:initialMinutes};
  const times = samples.map(s => s.seconds).sort((a,b) => a-b);
  const median = (times[Math.floor(times.length/2)] + times[Math.floor((times.length-1)/2)]) / 2;
  let elapsed = 0, bytes = 0, count = 0;
  for (const sample of samples) {
   if (times.length >= 3 && (sample.seconds < median / 3 || sample.seconds > median * 3)) continue;
   elapsed += sample.seconds; bytes += sample.bytes; count++;
  }
  // Two very different middle values can leave the median between clusters.
  // Keep the starting estimate in that case, until a representative pace emerges.
  if (!count) return {fraction, minutes:initialMinutes};
  const measuredRate = 60 * bytes / elapsed;
  const share = known.length ? Math.min(1,count/3) : 1;
  const rate = initialBytesPerMinute * (1-share) + measuredRate * share;
  const minutes = Math.max(1,Math.ceil(remaining / rate));
  return {fraction, minutes};
 }
 return {advance, estimate, start() { since ??= now(); }, pause() { since = null; }};
}
