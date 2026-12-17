// SPDX-License-Identifier: CC-BY-SA-4.0
// Reject whole offscreen subtrees before measuring individual text nodes.
// A range returns a rectangle for each wrapped line or bidi/inline fragment.
function visibleReadingLines(doc, width, height, rtl, top = 0) {
 const two = getComputedStyle(doc.documentElement).columnCount === '2';
 const visible = r => r.right > 0 && r.left < width && r.bottom > top && r.top < top + height;
 const nodes = doc.createTreeWalker(doc.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
  acceptNode(node) {
   if (node.nodeType === Node.TEXT_NODE)
    return /\S/.test(node.data) && doc.defaultView.getComputedStyle(node.parentElement).visibility === 'visible'
     ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
   if (node.matches('script,style,svg,math,rt,rp,textarea,select,[hidden],[aria-hidden="true"]')) return NodeFilter.FILTER_REJECT;
   // display:contents has no box but its children may be visible.
   const box = node.getBoundingClientRect();
   return !box.width || visible(box) ? NodeFilter.FILTER_SKIP : NodeFilter.FILTER_REJECT;
  }
 });
 const range = doc.createRange(), rows = [];
 for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
  range.selectNodeContents(node);
  for (const rect of range.getClientRects()) {
   if (rect.width < 1 || rect.height < 1 || !visible(rect)) continue;
   const column = two && (rect.left + rect.right) / 2 >= width / 2 ? 1 : 0;
   const row = rows.find(line => line.column === column &&
    Math.min(line.bottom, rect.bottom) - Math.max(line.top, rect.top) >
     Math.min(line.bottom - line.top, rect.height) * 0.55);
   if (row) {
    row.top = Math.min(row.top, rect.top);
    row.bottom = Math.max(row.bottom, rect.bottom);
   } else {
    rows.push({column, top:rect.top, bottom:rect.bottom,
     firstNode:node, firstRect:rect});
   }
  }
 }
 return rows.sort((a,b) => (rtl ? b.column - a.column : a.column - b.column) || a.top - b.top);
}

// A text node may wrap through several columns. Find the first UTF-16 character
// whose rendered range enters this fragment, in DOM reading order (also for RTL).
function readingLineStart(row) {
 if (!row) return null;
 const {firstNode:node, firstRect:fragment}=row;
 const range=node.ownerDocument.createRange();
 range.setStart(node,0);
 let low=0, high=node.length-1;
 while (low<high) {
  const mid=Math.floor((low+high)/2);
  range.setEnd(node,mid+1);
  const reachesLine=Array.from(range.getClientRects()).some(r=>
   Math.min(r.right,fragment.right)>Math.max(r.left,fragment.left) &&
   Math.min(r.bottom,fragment.bottom)-Math.max(r.top,fragment.top)>fragment.height*.5);
  if (reachesLine) high=mid;
  else low=mid+1;
 }
 if (low>0 && /[\uDC00-\uDFFF]/.test(node.data[low])) --low;
 range.setStart(node,low);
 range.collapse(true);
 return range;
}

// Keep the shell overlay transparent to mouse hit-testing. In the chapter, route
// touches by their starting position against the band's animated screen rectangle.
function createLineGuide({reader, revealSpread, scrollReader, manualMove, resume}) {
 const band = document.getElementById('line-guide');
 let landAtEnd = false;
 let lines = [], current = null, anchor = null, gesture = null, hover = null, raf = 0;

 function stopGesture() {
  if (!gesture) return;
  gesture = null;
  band.classList.remove('held');
 }
 function suspend(forget = false, backward = false) {
  stopGesture();
  band.classList.remove('glide');
  cancelAnimationFrame(raf);
  raf = 0;
  hover = null;
  current = null;
  lines = [];
  band.hidden = true;
  if (forget) { anchor = null; landAtEnd = backward; }
 }

 function near(x, y, snap) {
  const {frame} = reader();
  if (!snap && (x<0 || x>=frame.clientWidth)) return null;
  const column = getComputedStyle(frame.contentDocument.documentElement).columnCount === '2'
   && x >= frame.clientWidth / 2 ? 1 : 0;
  let best = null, distance = Infinity;
  for (const row of lines) {
   if (row.column !== column) continue;
   if (!snap && (y < row.top || y > row.bottom)) continue;
   const dy = Math.abs(y - (row.top + row.bottom) / 2);
   if (dy < distance) { best = row; distance = dy; }
  }
  return best;
 }
 function bounds() {
  const hidden = document.body.classList.contains('controls-hidden');
  return [hidden ? 0 : document.getElementById('toolbar').getBoundingClientRect().bottom,
   hidden ? innerHeight : document.getElementById('footer').getBoundingClientRect().top];
 }
 function paint(row) {
  const {frame, rtl} = reader();
  current = row;
  const [top,bottom] = bounds();
  const root = getComputedStyle(frame.contentDocument.documentElement);
  const cols = root.columnCount === '2' ? 2 : 1;
  const column = row?.column ?? (rtl ? cols-1 : 0);
  const width = frame.clientWidth / cols;
  // The guide nearly fills the slot even when the reader has wide text margins.
  const edgeInset = 4;
  const left = column * width + edgeInset;
  const height = row ? row.bottom-row.top+2 : parseFloat(getComputedStyle(frame.contentDocument.body).fontSize)*1.3;
  const y = row ? row.top-1 : landAtEnd ? bottom-height-4 : Math.max(top+4, parseFloat(root.paddingTop));
  band.hidden = false;
  Object.assign(band.style, {transform:`translate3d(${left}px,${y}px,0)`,
   width:Math.max(1,width-2*edgeInset)+'px', height:height+'px'});
 }
 function remember(row) {
  anchor = character(readingLineStart(row));
 }
 function character(range) {
  const node = range?.startContainer;
  if (node?.nodeType !== Node.TEXT_NODE || !node.length) return null;
  const start = Math.min(range.startOffset, node.length-1);
  const char = node.ownerDocument.createRange();
  char.setStart(node, start);
  char.setEnd(node, start + 1);
  return char;
 }
 function landing() {
  const [top,bottom] = bounds();
  const visible = lines.filter(row => (row.top+row.bottom)/2 >= top && (row.top+row.bottom)/2 <= bottom);
  const candidates = visible.length ? visible : lines;
  return candidates[landAtEnd ? candidates.length-1 : 0] || null;
 }
 function fixed(height) {
  if (!reader().enabled || !document.getElementById('contents-panel').hidden) { band.hidden = true; return; }
  band.classList.remove('glide','held');
  if (height) band.style.height = height+'px';
  else if (band.hidden) band.style.height = (reader().fontSize*1.3)+'px';
  band.style.width = Math.max(1,innerWidth-8)+'px';
  band.style.transform = `translate(4px,calc(${innerHeight/2}px - 50%))`;
  band.hidden = false;
 }
 function refresh() {
  if (scrollReader()) { fixed(); return; }
  const {frame, enabled, ready, rtl} = reader();
  suspend(!enabled);
  if (!ready || !enabled) return;
  const doc = frame.contentDocument;
  lines = visibleReadingLines(doc, frame.clientWidth, frame.clientHeight, rtl);
  const rect = anchor?.startContainer.ownerDocument === doc && anchor.getClientRects()[0];
  const row = rect && near((rect.left+rect.right)/2, (rect.top+rect.bottom)/2, false);
  if (!row) anchor = null;
  paint(row || landing());
 }
 function track(doc) {
  doc.addEventListener('pointermove', e => {
   const state = reader();
   if (state.speaking || gesture || e.pointerType !== 'mouse' || e.buttons || !state.enabled || !state.ready || !doc.getSelection()?.isCollapsed) return;
   hover = [e.clientX, e.clientY];
   if (!raf) raf = requestAnimationFrame(() => {
    raf = 0;
    const row = near(...hover, false);
    if (row && row !== current) {
     band.classList.toggle('glide', !band.hidden && current !== null);
     manualMove();paint(row); remember(row);
    }
   });
  });

  // Intercept the entire contact before the chapter's page and link handlers.
  // WebKit also needs a non-passive touchstart to suppress native text selection.
  const capture = {capture:true, passive:false};
  let suppressUntil = 0;
  function consume(e) {
   if (e.cancelable) e.preventDefault();
   e.stopImmediatePropagation();
  }
  function begin(x, y, finger) {
   if (gesture || band.hidden || !reader().ready) return false;
   const rect = band.getBoundingClientRect();
   if (x<rect.left || x>rect.right || y<rect.top || y>rect.bottom) return false;
   cancelAnimationFrame(raf); raf=0; hover=null;
   const maxLift = finger ? Math.min(56, Math.max(36, rect.height/2+24)) : 0;
   const resumeOnRelease=reader().speaking;
   manualMove();
   const grabbed=near(x,(rect.top+rect.bottom)/2,true);
   if (grabbed) paint(grabbed);
   gesture = {x, y, resumeOnRelease, maxLift, lift:0, bottom:bounds()[1], pointer:null, touch:null};
   band.classList.add('held','glide');
   return true;
  }
  function move(x, y) {
   const distance = Math.hypot(x-gesture.x, y-gesture.y);
   gesture.lift = Math.max(gesture.lift, Math.min(gesture.maxLift, distance*0.8));
   const lift = Math.min(gesture.lift, Math.max(0, gesture.bottom-y));
   const row=near(x,y-lift,true);
   if (row && row!==current) paint(row);
  }
  function finish(cancelled) {
   const restart=gesture.resumeOnRelease && !cancelled;
   suppressUntil=performance.now()+500;
   if (current) remember(current);
   stopGesture();
   if(restart)resume();
  }
  doc.addEventListener('pointerdown', e => {
   if (!e.isPrimary) { if (gesture) consume(e); return; }
   suppressUntil=0;
   if ((e.pointerType==='mouse' && !reader().speechActive) || e.button!==0 || !begin(e.clientX,e.clientY,e.pointerType==='touch')) return;
   gesture.pointer=e.pointerId;
   if (e.pointerType==='mouse') {
    try {doc.documentElement.setPointerCapture(e.pointerId);} catch {}
   }
   consume(e);
  },capture);
  doc.addEventListener('pointermove', e => {
   if (gesture?.pointer!==e.pointerId) return;
   consume(e); move(e.clientX,e.clientY);
  },capture);
  for (const type of ['pointerup','pointercancel']) doc.addEventListener(type,e=>{
   if (gesture?.pointer!==e.pointerId) return;
   consume(e);
   if (gesture.touch===null) finish(type==='pointercancel');
  },capture);
  doc.addEventListener('touchstart', e => {
   const t=e.changedTouches[0];
   if (!gesture) {
    suppressUntil=0;
    if (e.touches.length!==1 || !begin(t.clientX,t.clientY,t.touchType!=='stylus')) return;
   }
   if (gesture.touch===null) gesture.touch=t.identifier;
   consume(e);
  },capture);
  doc.addEventListener('touchmove', e => {
   if (!gesture) return;
   consume(e);
   const t=Array.from(e.changedTouches).find(t=>t.identifier===gesture.touch);
   if (t) move(t.clientX,t.clientY);
  },capture);
  for (const type of ['touchend','touchcancel']) doc.addEventListener(type,e=>{
   if (!gesture) return;
   consume(e);
   if (Array.from(e.changedTouches).some(t=>t.identifier===gesture.touch)) finish(type==='touchcancel');
  },capture);
  for (const type of ['click','contextmenu','selectstart']) doc.addEventListener(type,e=>{
   if (gesture || performance.now()<suppressUntil) consume(e);
  },capture);
 }
 function step(delta) {
  manualMove();
  if (scrollReader()) { scrollReader().centerLine(delta); return; }
  const index = Math.min(lines.length-1, Math.max(0, lines.indexOf(current) + delta));
  if (lines[index]) { paint(lines[index]); remember(lines[index]); }
 }
 band.addEventListener('keydown', e => {
  if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
   e.preventDefault(); e.stopPropagation(); step(e.key === 'ArrowUp' ? -1 : 1);
  }
 });
 band.addEventListener('click', e => { if (e.detail === 0) step(1); });

 function follow(range) {
  if(scrollReader()) return scrollReader().centerRange(range,true);
  const {frame,enabled,ready}=reader();
  if(!enabled || range.startContainer.ownerDocument!==frame.contentDocument)return false;
  anchor=range;
  if(!ready)return false;
  const box=range.getClientRects()[0];
  if(!box?.height)return false;
  const x=(box.left+box.right)/2;
  if(revealSpread(x,true))return true;
  const row=near(x,(box.top+box.bottom)/2,true);
  if(row && row!==current){band.classList.toggle('glide',!band.hidden);paint(row);}
  return !!row;
 }
 function moveToRange(range) {
  const {frame, enabled, ready} = reader();
  if (scrollReader()) {
   const target=character(range);
   if(!enabled || !ready || !target)return false;
   manualMove();return scrollReader().centerRange(target);
  }
  if (!enabled || !ready || range?.startContainer?.ownerDocument !== frame.contentDocument) return false;
  const target = character(range), rect = target?.getClientRects()[0];
  if (!rect?.width || !rect.height) return false;
  manualMove();anchor = target;
  if (!revealSpread((rect.left+rect.right)/2)) refresh();
  return true;
 }
 // The offset counts UTF-16 code units in the element's descendant text nodes.
 // Passing a Range avoids rebuilding a locator when speech already has a DOM range.
 function moveTo(selector, offset = 0) {
  const {frame, enabled, ready} = reader();
  if (!ready || !enabled || !Number.isSafeInteger(offset) || offset < 0) return false;
  const doc = frame?.contentDocument;
  if (!doc) return false;
  let el;
  try { el = doc.body.querySelector(selector); } catch { return false; }
  if (selector === 'body') el = doc.body;
  if (!el) return false;
  const nodes = doc.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let node = nodes.nextNode(); node; node = nodes.nextNode()) {
   if (offset < node.length) {
    const range = doc.createRange();
    range.setStart(node, offset);
    return moveToRange(range);
   }
   offset -= node.length;
  }
  return false;
 }
 return {refresh, fixed, suspend, track, follow,
  readingPosition() {
   if (band.hidden) return null;
   if (scrollReader()) return scrollReader().readingPosition();
   return current ? {chapter:reader().chapter,range:readingLineStart(current)} : null;
  },
  reposition() { if (scrollReader()) fixed(); else if (!band.hidden) paint(current); }, api:{moveTo, moveToRange, reset() { manualMove();anchor = null; landAtEnd = false; refresh(); }}};
}
