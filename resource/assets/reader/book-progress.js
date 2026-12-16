// SPDX-License-Identifier: CC-BY-SA-4.0
// Each spread accounts for an equal share of its spine item's uncompressed bytes.
// Samples belong to this book and reading session, independent of the current layout.
function createBookProgress(chapters, now = Date.now) {
 const weights = chapters.map(chapter => Math.max(1, chapter.bytes || 1));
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
  if (samples.length < 3) return {fraction, minutes:null};
  const times = samples.map(s => s.seconds).sort((a,b) => a-b);
  const mid = Math.floor(times.length/2);
  const median = (times[mid] + times[Math.floor((times.length-1)/2)]) / 2;
  let elapsed = 0, bytes = 0, count = 0;
  for (const sample of samples) {
   if (sample.seconds < median / 3 || sample.seconds > median * 3) continue;
   elapsed += sample.seconds; bytes += sample.bytes; count++;
  }
  const minutes = count < 3 ? null : Math.max(1, Math.ceil((total-read) * elapsed / bytes / 60));
  return {fraction, minutes};
 }
 return {advance, estimate, start() { since ??= now(); }, pause() { since = null; }};
}
