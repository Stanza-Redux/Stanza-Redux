// SPDX-License-Identifier: CC-BY-SA-4.0
// A cover sized to 100vh means one reader screen. In a content-height iframe,
// leaving that unit relative to the iframe would grow it again on every resize.
function fixChapterViewport(doc) {
 const units = /url\((?:"(?:\\.|[^"])*"|'(?:\\.|[^'])*'|[^)])*\)|"(?:\\.|[^"])*"|'(?:\\.|[^'])*'|(-?(?:\d*\.)?\d+)(?:sv|lv|dv|v)(h|min|max)\b/gi;
 function declarations(style) {
  if (!/v(?:h|min|max)\b/i.test(style.cssText)) return;
  for (const name of Array.from(style)) {
   const before = style.getPropertyValue(name);
   const after = before.replace(units, (token, number, unit) => number === undefined ? token :
    `calc(${number} * var(--stanza-v${unit.toLowerCase()}))`);
   if (before !== after) style.setProperty(name,after,style.getPropertyPriority(name));
  }
 }
 const seen = new Set();
 function sheet(stylesheet) {
  if (!stylesheet || seen.has(stylesheet)) return;
  seen.add(stylesheet);
  let rules;
  try { rules = stylesheet.cssRules; } catch { return; }
  for (const rule of rules || []) {
   if (rule.style) declarations(rule.style);
   if (rule.styleSheet) sheet(rule.styleSheet);
   if (rule.cssRules) sheet(rule);
  }
 }
 for (const stylesheet of doc.styleSheets) sheet(stylesheet);
 for (const el of doc.querySelectorAll('[style]')) declarations(el.style);
}

// One native scroll surface; each spine item keeps its own document, URLs, CSS and CSP.
// Distant chapters retain only their measured height. Grow a chapter above the reading
// position without moving the text under the reader's finger.
function createScrollingBook({chapters, url, prepare, style, onPosition, onError, guided, blocked, guide, inset, settled, manualMove}) {
 const view = document.getElementById('scroll-book');
 view.hidden = false;
 // Native WebViews can retain a zero initial CSS viewport even after innerHeight
 // reflects the host. Size the scroll surface before estimating any chapter height.
 function sizeViewport() {
  view.style.width = Math.max(1,innerWidth)+'px';
  view.style.height = Math.max(1,innerHeight)+'px';
  document.body.style.height = view.style.height;
 }
 sizeViewport();
 let pending = null, disposed = false, timer = 0, paint = 0, lastPaint = 0, touching = false;
 const mounted = new Set();
 let snappedEdge = null;
 const slots = chapters.map((entry, index) => {
  const box = document.createElement('div');
  box.dataset.chapter = index;
  box.style.height = Math.max(1, view.clientHeight) + 'px';
  return {box, entry, frame:null, doc:null, observer:null, loadCheck:0, measured:false, near:false};
 });
 view.replaceChildren(...slots.map(s => s.box));
 const clamp = (value, min, max) => Math.min(max, Math.max(min, value));
 const reference = () => guided() ? view.clientHeight / 2 : inset()[0];
 // offsetTop and offsetHeight are integer CSS pixels. Compare the reading point
 // on the same grid: a native scrollTop can land a fraction short of a chapter.
 const readingY = () => Math.round(view.scrollTop + reference());
 function padding() {
  const [top, bottom] = inset();
  // Old padding can keep the border box taller than a newly shortened viewport.
  const middle = Math.max(1,innerHeight) / 2;
  view.style.paddingTop = (guided() ? middle : top) + 'px';
  view.style.paddingBottom = (guided() ? middle : bottom) + 'px';
 }
 function at(y) {
  let lo = 0, hi = slots.length - 1;
  while (lo < hi) {
   const mid = Math.ceil((lo + hi) / 2);
   if (slots[mid].box.offsetTop <= y) lo = mid;
   else hi = mid - 1;
  }
  return lo;
 }
 function position() {
  const y = readingY();
  const edge = snappedEdge && Math.abs(view.scrollTop-snappedEdge.y)<1 ? snappedEdge.progress : null;
  const end = edge===1 || view.scrollTop + view.clientHeight >= view.scrollHeight - 1;
  const chapter = end ? slots.length - 1 : at(y);
  const {box, doc} = slots[chapter];
  const progress = end ? 1 : edge===0 ? 0 : clamp((y - box.offsetTop) / box.offsetHeight, 0, 1);
  const [top,bottom] = inset();
  const pages = Math.max(1, Math.ceil(box.offsetHeight / Math.max(1,view.clientHeight - top - bottom)));
  return {chapter, progress, page:Math.min(pages - 1, Math.floor(progress * pages)), pages, ready:!!doc};
 }
 function publish(commit) {
  if (disposed || pending) return;
  const pos = position();
  onPosition(pos, commit && pos.ready);
 }
 function measure(slot) {
  if (!slot.doc) return;
  // Measure the content, not the iframe viewport (which still has its previous height).
  const height = Math.max(1, Math.ceil(slot.doc.body.getBoundingClientRect().height));
  const delta = height - slot.box.offsetHeight;
  if (!delta) return;
  const above = slot.box.offsetTop + slot.box.offsetHeight <= readingY();
  slot.box.style.height = height + 'px';
  if (above) view.scrollTop += delta;
  schedule();
 }
 function land() {
  if (!pending) return;
  const {chapter, progress, fragment} = pending, slot = slots[chapter];
  if (!slot.measured) return;
  let offset = progress * Math.max(0,slot.box.offsetHeight - 1);
  if (fragment) {
   let id;
   try { id = decodeURIComponent(fragment); } catch { id = fragment; }
   const target = slot.doc.getElementById(id);
   if (target) offset = target.getBoundingClientRect().top;
  }
  pending = null;
  // Integer scroll offsets can round a half-pixel chapter start into the previous slot.
  view.scrollTop = Math.ceil(slot.box.offsetTop + offset - reference());
  centerLine(0,true);
  publish(true);
  schedule();
 }
 // A prefetched frame can have a complete document before its WebView delivers
 // the load event. Use the same initialization on load, on seek and on scroll settle.
 function adopt(slot) {
  const frame = slot.frame;
  if (disposed || !frame) return false;
  try {
   const doc = frame.contentDocument;
   if (!doc?.body || doc.readyState === 'loading' || doc.URL !== frame.src) return false;
   clearTimeout(slot.loadCheck);
   if (doc === slot.doc) return true;
   slot.observer?.disconnect();
   slot.measured = false;
   prepare(doc,slot.entry);
   slot.doc = doc;
   slot.observer = new ResizeObserver(() => { if (slot.doc === doc) measure(slot); });
   slot.observer.observe(doc.body);
   doc.addEventListener('touchmove', manualMove, {passive:true});
   doc.addEventListener('wheel', manualMove, {passive:true});
   doc.addEventListener('touchstart', contact, {passive:true});
   doc.addEventListener('touchend', lift, {passive:true});
   doc.addEventListener('touchcancel', lift, {passive:true});
   measure(slot);
   settled(doc, () => {
    if (disposed || slot.doc !== doc) return;
    measure(slot); slot.measured = true;
    if (pending && slots[pending.chapter] === slot) land();
   });
   schedule();
  } catch (error) { onError(slot.entry,error); }
  return true;
 }
 function mount(slot) {
  if (slot.frame) { adopt(slot); return; }
  const frame = document.createElement('iframe');
  frame.setAttribute('sandbox','allow-same-origin allow-scripts');
  frame.setAttribute('scrolling','no');
  frame.title = slot.entry.title;
  slot.frame = frame; mounted.add(slot);
  frame.onload = () => adopt(slot);
  frame.src = url(slot.entry);
  slot.box.append(frame);
  // Reconcile a missed notification even on a still screen. Existing documents
  // normally arrive through onload; a slow resource can still deliver it later.
  function check(delay) {
   slot.loadCheck = setTimeout(() => {
    if (slot.frame === frame && !adopt(slot) && delay < 1600) check(delay * 2);
   },delay);
  }
  check(100);
 }
 function unmount(slot) {
  clearTimeout(slot.loadCheck);
  slot.observer?.disconnect();
  slot.observer = null;
  if (slot.frame) { slot.frame.onload = null; slot.frame.remove(); }
  slot.frame = slot.doc = null; slot.measured = false; mounted.delete(slot);
 }
 const nearby = new IntersectionObserver(entries => {
  if (disposed) return;
  for (const entry of entries) {
   const index = Number(entry.target.dataset.chapter), slot = slots[index];
   slot.near = entry.isIntersecting;
   if (slot.near || pending?.chapter === index) mount(slot);
   else if (!touching && !slot.doc?.getSelection()?.toString()) unmount(slot);
  }
 }, {root:view, rootMargin:'125% 0px'});
 function seek(chapter, progress = 0, fragment = '') {
  snappedEdge = null;
  pending = {chapter:clamp(chapter,0,slots.length-1), progress:clamp(progress,0,1), fragment};
  const slot = slots[pending.chapter];
  view.scrollTop = slot.box.offsetTop + pending.progress * (slot.box.offsetHeight-1) - reference();
  mount(slot);
  land();
 }
 function lines(chapter) {
  const result = [], height = view.clientHeight, top = view.scrollTop;
  const first = chapter ?? at(top), last = chapter ?? at(top + height);
  for (let i = first; i <= last; ++i) {
   const {doc,box} = slots[i];
   if (!doc) continue;
   const origin = box.offsetTop - top;
   for (const row of visibleReadingLines(doc,view.clientWidth,height,false,-origin)) {
    result.push({row,chapter:i,center:origin+(row.top+row.bottom)/2, height:row.bottom-row.top+2});
   }
  }
  return result;
 }
 function nearestLine(direction) {
  const center = view.clientHeight/2;
  let best = null;
  // Whitespace at a section opening belongs to that section. Snapping into the
  // previous one would undo a contents jump or roll back a completed crossing.
  const chapter = direction ? null : at(readingY());
  for (const row of lines(chapter)) {
   const delta = row.center - center;
   if (direction && delta * direction < 2) continue;
   if (!best || Math.abs(delta) < Math.abs(best.center-center)) best = row;
  }
  return best;
 }
 function centerLine(direction = 0, seek = false) {
  if (!guided() || blocked() || pending || touching || disposed) return;
  if ([...mounted].some(slot => slot.doc?.getSelection()?.isCollapsed === false)) return;
  const center=view.clientHeight/2, best=nearestLine(direction);
  if (!best) return;
  guide(best.height);
  // An illustration or an intentional blank must remain scrollable in small increments.
  const delta = best.center - center;
  if (Math.abs(delta) > .75 && (direction || seek || Math.abs(delta) <= Math.max(best.height*1.5,32))) {
   const edge = view.scrollTop<=1 ? 0 : view.scrollTop+view.clientHeight>=view.scrollHeight-1 ? 1 : null;
   view.scrollTop += delta;
   snappedEdge = edge===null ? null : {y:view.scrollTop,progress:edge};
  }
 }
 function finish() {
  for (const slot of mounted) if (!slot.doc) adopt(slot);
  if (!touching) centerLine();
  publish(true);
 }
 function schedule() {
  if (disposed) return;
  if (!paint) paint = requestAnimationFrame(now => {
   paint = 0;
   if (now - lastPaint >= 75) { publish(false); lastPaint = now; }
  });
  clearTimeout(timer);
  timer = setTimeout(finish,160);
 }
 function contact() { touching = true; clearTimeout(timer); }
 function lift(e) {
  touching = e.touches.length > 0;
  if (!touching) for (const slot of mounted) {
   if (!slot.near && (!pending || slots[pending.chapter]!==slot) && !slot.doc?.getSelection()?.toString()) unmount(slot);
  }
  schedule();
 }
 function restyle(chapter, progress) {
  sizeViewport(); padding();
  for (const slot of mounted) if (slot.doc) { style(slot.doc); measure(slot); }
  seek(chapter,progress);
 }
 let lastSpeechTarget=null;
 function centerRange(range,smooth=false) {
  const slot = slots.find(s => s.doc && s.doc === range?.startContainer.ownerDocument);
  if (!slot || !guided() || blocked()) return false;
  const rect = range.getClientRects()[0];
  if (!rect?.height) return false;
  const target=slot.box.offsetTop + rect.top + rect.height/2 - view.clientHeight/2;
  if(smooth && lastSpeechTarget!==null && Math.abs(target-lastSpeechTarget)<1)return true;
  lastSpeechTarget=smooth?target:null;
  view.scrollTo({top:target,behavior:smooth&&!matchMedia('(prefers-reduced-motion: reduce)').matches?'smooth':'auto'});
  guide(rect.height+2);
  publish(true);
  return true;
 }
 padding();
 for (const slot of slots) nearby.observe(slot.box);
 function scrollbarDown(e) {
  if (e.pointerType==='mouse' && e.target===view) manualMove();
 }
 view.addEventListener('pointerdown',scrollbarDown);
 view.addEventListener('touchmove',manualMove,{passive:true});
 view.addEventListener('wheel',manualMove,{passive:true});
 view.addEventListener('scroll',schedule,{passive:true});
 view.addEventListener('touchstart',contact,{passive:true});
 view.addEventListener('touchend',lift,{passive:true});
 view.addEventListener('touchcancel',lift,{passive:true});
 return {seek,restyle,centerRange,centerLine,position,
  readingPosition(){
   const line=nearestLine(0);
   return line ? {chapter:line.chapter,range:readingLineStart(line.row)} : null;
  },
  settleSpeech(){if(lastSpeechTarget!==null)view.scrollTo({top:lastSpeechTarget,behavior:'instant'});},
  updatePadding(){const before=slots[0].box.offsetTop;padding();view.scrollTop+=slots[0].box.offsetTop-before;lastSpeechTarget=null;},
  frameFor:i=>slots[i]?.measured?slots[i].frame:null,
  activeFrame:() => slots[position().chapter].frame,
  locator:() => pending || position(),
  by(pixels) { view.scrollBy({top:pixels,behavior:'auto'}); schedule(); },
  flush:() => publish(true),
  dispose() {
   disposed = true; nearby.disconnect(); clearTimeout(timer); cancelAnimationFrame(paint);
   view.removeEventListener('pointerdown',scrollbarDown);
   view.removeEventListener('touchmove',manualMove);view.removeEventListener('wheel',manualMove);
   view.removeEventListener('scroll',schedule); view.removeEventListener('touchstart',contact);
   view.removeEventListener('touchend',lift); view.removeEventListener('touchcancel',lift);
   for (const slot of mounted) unmount(slot);
   view.replaceChildren(); view.hidden = true;
  }
 };
}
