// SPDX-License-Identifier: CC-BY-SA-4.0
// Keep speech offsets in the same UTF-16 coordinate system as DOM Ranges,
// AVSpeechSynthesizer and Android TextToSpeech. Inline markup can split one word.
function speechBlocks(doc, language) {
 const blocks = [], styles = new WeakMap();
 const style = el => { if (!styles.has(el)) styles.set(el,doc.defaultView.getComputedStyle(el)); return styles.get(el); };
 let newBlock=false;
 const walker = doc.createTreeWalker(doc.body,NodeFilter.SHOW_ELEMENT|NodeFilter.SHOW_TEXT,{
  acceptNode(node) {
   if (node.nodeType === Node.TEXT_NODE) return NodeFilter.FILTER_ACCEPT;
   if (node.matches('script,style,svg,math,rt,rp,textarea,select,[hidden],[aria-hidden="true"]') || style(node).display === 'none')
    return NodeFilter.FILTER_REJECT;
   return node.localName==='br' ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
  }
 });
 for (let node=walker.nextNode();node;node=walker.nextNode()) {
  if(node.nodeType!==Node.TEXT_NODE){newBlock=true;continue;}
  const el=node.parentElement;
  if (!node.length || style(el).visibility!=='visible') continue;
  let parent=el;
  while (parent!==doc.body && ['inline','contents'].includes(style(parent).display)) parent=parent.parentElement;
  const localized=el.closest('[lang],[xml\\:lang]');
  const lang=localized?.getAttribute('lang') || localized?.getAttribute('xml:lang') || language || '';
  let block=blocks.at(-1);
  if (newBlock || !block || block.parent!==parent || block.lang!==lang) {
   newBlock=false;block={parent,lang,text:'',runs:[]};blocks.push(block);
  }
  const start=block.text.length;
  block.text+=node.data.replace(/[\r\n\t]/g,' ');
  block.runs.push({node,start,end:block.text.length});
 }
 return blocks.filter(b=>/\S/u.test(b.text));
}

function speechRange(block, offset) {
 let lo=0,hi=block.runs.length-1;
 while(lo<hi){const mid=(lo+hi)>>1;if(block.runs[mid].end<=offset)lo=mid+1;else hi=mid;}
 const {node,start}=block.runs[lo], pos=offset-start;
 const r=node.ownerDocument.createRange();
 r.setStart(node,pos);r.setEnd(node,Math.min(node.length,pos+(node.data.codePointAt(pos)>0xffff?2:1)));
 return r;
}
function speechWords(block) {
 if (!block.words) {
  let tokens;
  try {
   tokens=[...new Intl.Segmenter(block.lang||undefined,{granularity:'word'}).segment(block.text)]
    .filter(s=>/\S/u.test(s.segment)).map(s=>s.index);
  } catch {
   tokens=Array.from(block.text.matchAll(/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]|[^\s\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]+/gu),m=>m.index);
  }
  block.words=tokens;
 }
 return block.words;
}
function speechSentenceEnd(block,start) {
 if (!block.ends) {
  try {
   block.ends=Array.from(new Intl.Segmenter(block.lang||undefined,{granularity:'sentence'}).segment(block.text),s=>s.index+s.segment.length);
  } catch {
   block.ends=Array.from(block.text.matchAll(/[.!?。！？]+(?:\s+|$)/gu),m=>m.index+m[0].length);
  }
 }
 return block.ends.find(end=>end>start)??block.text.length;
}
// Bound individual requests even when a chapter is a single unpunctuated paragraph.
function speechBreak(block, start, firstRect, ctx, timed) {
 const limit = start + 420;
 let end = Math.min(speechSentenceEnd(block, start), limit);
 const words = speechWords(block);
 const scrollX = ctx.frame.contentWindow.scrollX || 0;
 const width = Math.max(1, ctx.frame.clientWidth / ctx.columns);
 const column = rect => Math.floor((rect.left + scrollX) / width);
 let lo = 0, hi = words.length;
 while (lo < hi) {
  const mid = (lo + hi) >>> 1;
  if (words[mid] <= start) lo = mid + 1;
  else hi = mid;
 }
 let lastWord = null;
 for (let index = lo; index < words.length && words[index] <= end; ++index) {
  lastWord = words[index];
  if (timed || lastWord === end) continue;
  const box = speechRange(block, lastWord).getClientRects()[0];
  if (box && (column(box) !== column(firstRect) ||
      Math.abs(box.top - firstRect.top) > Math.min(box.height, firstRect.height) * .55)) {
   return lastWord;
  }
 }
 if (end === limit && end < block.text.length && lastWord !== null) end = lastWord;
 if (end < block.text.length && /[\uDC00-\uDFFF]/.test(block.text[end])) --end;
 return end;
}

function createReadAloud({context,showChapter,follow,guideChanged,guidePosition,settleSpeech,send,failed}) {
 const button=document.getElementById('read-aloud');
 let playing=false, paused=false, awaiting=false, timer=0, id=0, wordsObserved=false;
 let doc=null, chapter=-1, blocks=[], blockIndex=0, offset=0, end=0, requestedChapter=null;
 let labels={}, capability='none', timedLanguage=null;
 let utteranceStart=0, seekGuide=false, pausedLine=null;
 function paint() {
  const title=playing?labels.pauseSpeech:paused?labels.resumeSpeech:labels.readAloud;
  button.hidden=capability==='none';button.title=title||'';button.setAttribute('aria-label',title||'');
  button.setAttribute('aria-pressed',String(playing));
 }
 function stop(keep=false, manual=false) {
  const wasActive=playing||paused;
  if (keep && !manual) settleSpeech();
  clearTimeout(timer);timer=0;
  if (playing) send('speech-stop',{id});
  ++id; playing=false; awaiting=false; paused=keep;
  if (!paused) {doc=null;blocks=[];requestedChapter=null;}
  paint();
  if (wasActive!==paused) guideChanged();
  seekGuide=manual;
  pausedLine=keep&&!manual?guidePosition():null;
 }
 function reposition() {
  if (playing) stop(true,true);
  if (paused) {seekGuide=true;requestedChapter=null;}
 }
 function firstVisible(ctx) {
  const top=ctx.top, bottom=ctx.bottom, width=ctx.frame.clientWidth, origin=ctx.frame.getBoundingClientRect().top;
  for(let i=0;i<blocks.length;++i){
   const b=blocks[i], visible=r=>r.right>0 && r.left<width && r.bottom+origin>top && r.top+origin<bottom;
   if (![...b.parent.getClientRects()].some(visible)) continue;
   for(const start of speechWords(b)){
    const r=speechRange(b,start).getClientRects()[0];
    if(r && visible(r) && r.height && r.width) return [i,start];
   }
  }
  return null;
 }
 function queue() {
  if(!playing || awaiting || timer)return;
  timer=setTimeout(()=>{timer=0;advance();},0);
 }
 function advance() {
  if(!playing || awaiting)return;
  const ctx=context(requestedChapter ?? (doc ? chapter : null));
  if(!ctx.ready || !ctx.frame?.contentDocument?.body || (requestedChapter!==null && requestedChapter!==ctx.chapter))return;
  const current=ctx.frame.contentDocument;
  if(doc!==current){
   doc=current;chapter=ctx.chapter;blocks=speechBlocks(doc,ctx.language);blockIndex=0;offset=0;
   if(requestedChapter===null) {
    const start=firstVisible(ctx);
    if(start)[blockIndex,offset]=start;
    else if(ctx.progress>.01) blockIndex=blocks.length;
   }
   requestedChapter=null;
  }
  while(blockIndex<blocks.length){
   const b=blocks[blockIndex], next=b.text.slice(offset).search(/\S/u);
   if(next<0){++blockIndex;offset=0;continue;}
   offset+=next;
   const range=speechRange(b,offset);
   const first=range.getClientRects()[0];
   if(!first?.height || !first.width){offset=range.endOffset-range.startOffset+offset;continue;}
   // A voice that supplies only completion still moves the guide once per visual line.
   // Use longer utterances only after this language has demonstrated timing callbacks.
   if (timedLanguage !== b.lang) {
    timedLanguage = b.lang;
    wordsObserved = false;
   }
   end = speechBreak(b, offset, first, ctx, wordsObserved);
   const text = b.text.slice(offset, end).trimEnd();
   utteranceStart = offset;
   awaiting = true;
   const request = ++id;
   follow(range);
   send('speech',{id:request,text,language:b.lang});
   return;
  }
  if(chapter+1>=ctx.count){stop();return;}
  requestedChapter=chapter+1;showChapter(requestedChapter);
 }
 // Match the guide's rendered line to the text used for native utterances. Reuse
 // the chapter index while dragging between lines in the same document.
 function seekToGuide(position) {
  if (!position) return false;
  const {startContainer,startOffset}=position.range;
  const targetDoc=startContainer.ownerDocument;
  const ctx=context(position.chapter);
  if (ctx.frame?.contentDocument!==targetDoc) return false;
  const items=doc===targetDoc?blocks:speechBlocks(targetDoc,ctx.language);
  for (const [index,block] of items.entries()) {
   const run=block.runs.find(item=>item.node===startContainer);
   if (!run) continue;
   doc=targetDoc;chapter=ctx.chapter;blocks=items;
   blockIndex=index;offset=run.start+startOffset;
   return true;
  }
  return false;
 }
 function toggle() {
  if(playing){stop(true);return;}
  if(capability==='none'||!context().ready)return;
  const selected=guidePosition();
  const wasPaused=paused;
  const sameLine=selected?.range.startContainer===pausedLine?.range.startContainer &&
   selected?.range.startOffset===pausedLine?.range.startOffset;
  // A plain resume keeps the last spoken word. A changed line, including a
  // scrollbar move across chapter frames, starts at its first rendered character.
  if (!paused || seekGuide || !sameLine || doc!==context(chapter).frame?.contentDocument) {
   requestedChapter=null;
   if (!seekToGuide(selected)) {doc=null;blocks=[];}
  }
  seekGuide=false;pausedLine=null;
  playing=true;paused=false;paint();
  if(!wasPaused)guideChanged();
  queue();
 }
 function result(request,kind,at) {
  if(!playing||!awaiting||request!==id)return;
  if(kind==='boundary'){
   const b=blocks[blockIndex];if(!b||!Number.isInteger(at)||at<0||utteranceStart+at>=end)return;
   if(utteranceStart+at<offset)return;
   if(at>0) wordsObserved=capability==='boundaries';
   offset=utteranceStart+at;follow(speechRange(b,offset));return;
  }
  awaiting=false;
  if(kind!=='finished'){stop(kind==='stopped');if(kind==='failed')failed();return;}
  offset=end;queue();
 }
 button.onclick=toggle;
 return {get playing(){return playing;},get paused(){return paused;},get active(){return playing||paused;},
  configure(mode,strings){capability=mode||'none';labels=strings||{};timedLanguage=null;wordsObserved=false;paint();},toggle,result,queue,stop,reposition,
  rateChanged(){
   if (!playing || !awaiting) return;
   send('speech-stop',{id});
   ++id;awaiting=false;
   queue();
  },
  moved(){if(playing||paused)stop();},
  state:()=>({playing,paused,chapter,block:blockIndex,offset,request:id,wordsObserved})};
}
