// SPDX-License-Identifier: CC-BY-SA-4.0
(()=>{
'use strict';
// The font setting's stacks, by `prefs.font`: three system stacks, then the bundled faces in
// fonts/ (see fonts/README.md). The chapter document lives under book/, so each face's URL is
// resolved against this page, and the private family names never match an installed font.
const FONTS=['Georgia,serif','system-ui,sans-serif','ui-monospace,monospace',"'Stanza Montserrat',system-ui,sans-serif","'Stanza Noto Sans',system-ui,sans-serif","'Stanza Noto Serif',Georgia,serif","'Stanza Literata',Georgia,serif","'Stanza Atkinson',system-ui,sans-serif"];
const FONT_FACES=[['Stanza Montserrat','Montserrat-Regular.ttf','400'],['Stanza Noto Sans','NotoSans.ttf','100 900'],['Stanza Noto Serif','NotoSerif.ttf','100 900'],
 ['Stanza Literata','Literata.ttf','200 900'],['Stanza Literata','Literata-Italic.ttf','200 900','italic'],
 ['Stanza Atkinson','AtkinsonHyperlegibleNext.ttf','200 800'],['Stanza Atkinson','AtkinsonHyperlegibleNext-Italic.ttf','200 800','italic']
].map(([family,file,weight,style='normal'])=>`@font-face{font-family:'${family}';src:url('${new URL('fonts/'+file,document.baseURI).href}') format('truetype');font-weight:${weight};font-style:${style};font-display:block}`).join('');
let frame=document.getElementById('book');let book=null,prefs={},chapter=0,page=0,pages=1,ready=false,serial=0,loaded=null,requestedProgress=0,policyRevision=0;
let measuredChrome='', measuredInsets='';
// The screen's safe areas (notch, home indicator), which no margin setting puts text under.
let safeProbe=null;
function safeArea(){
 if(!safeProbe){
  safeProbe=document.createElement('div');
  safeProbe.id='safe-area-probe';
  safeProbe.setAttribute('aria-hidden','true');
  safeProbe.style.cssText='position:fixed;visibility:hidden;pointer-events:none;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)';
  document.body.append(safeProbe);
  chromeObserver.observe(safeProbe,{box:'border-box'});
 }
 const s=getComputedStyle(safeProbe);
 return [s.paddingTop,s.paddingRight,s.paddingBottom,s.paddingLeft].map(v=>parseFloat(v)||0);
}
function chromeSize(){return [document.getElementById('toolbar').offsetHeight,document.getElementById('footer').offsetHeight]}
function event(type,data={}){const a=document.getElementById('event');a.href='stanza://'+type+'?data='+encodeURIComponent(JSON.stringify(data));a.click()}
const resourceRoot=new URL('../book/',location.href);
function path(base,href){
 try {const url=new URL(href,new URL(base.split('/').map(encodeURIComponent).join('/'),resourceRoot));if(url.origin!==resourceRoot.origin||!url.pathname.startsWith(resourceRoot.pathname))return null;return decodeURIComponent(url.pathname.slice(resourceRoot.pathname.length))+url.hash;}catch{return null}
}
function releaseResources(el){el.onload=null;el.removeAttribute('srcdoc');el.src='about:blank'}
// Column overflow ends at the last occupied column, excluding the trailing margin
// (and an empty second column). Reserve the complete last spread before scrolling;
// otherwise scrollTo is clamped and the last page shifts toward the outer edge.
function reserveLastSpread(doc,width,count,rtl){
 const end=doc.createElement('div');end.setAttribute('aria-hidden','true');
 end.style.cssText=`position:absolute!important;left:${rtl?width-count*width:count*width-1}px!important;top:0!important;width:1px!important;height:1px!important;margin:0!important;padding:0!important;border:0!important;pointer-events:none!important;`;
 doc.stanzaEnd=end;doc.documentElement.append(end);
}
let speech=null;
const guided=()=>!!prefs.line_guide||!!speech?.active;
let readingProgress=null, settingsVisible=false, flow=null, savedScroll=null, scrollPercent=-1;
function chapterURL(entry) {
 return new URL(entry.path.split('/').map(encodeURIComponent).join('/'),resourceRoot).href+(policyRevision?'?stanza_policy='+policyRevision:'');
}
function blocked() { return settingsVisible || !document.getElementById('contents-panel').hidden; }
function scrollInsets() {
 const [top,bottom] = chromeSize(), margin = innerHeight*(prefs.vertical_margin??.15);
 return [Math.max(top,margin), Math.max(bottom,margin)];
}
function stopFlow() {
 if (!flow) return;
 flow.dispose(); flow=null; savedScroll=null; scrollPercent=-1;
}
function scrollPosition(pos, commit) {
 const changedPage = pos.chapter!==chapter || pos.page!==page;
 if (ready && changedPage) {
  const forward = (pos.chapter===chapter && pos.pages===pages && pos.page===page+1) ||
   (pos.chapter===chapter+1 && page===pages-1 && pos.page===0);
  if(pos.ready && forward) readingProgress?.advance(chapter,pages);
  else readingProgress?.pause();
 }
 const display = Math.round(pos.progress*100);
 const changed = !ready || pos.chapter!==chapter || pos.pages!==pages || pos.page!==page || display!==scrollPercent;
 chapter=pos.chapter; page=pos.page; pages=pos.pages; ready=pos.ready;
 if (!ready) {readingProgress?.pause();return;}
 speech?.queue();
 if (changed || commit) { positionChrome(); scrollPercent=display; }
 readingClock();
 if (commit && (savedScroll?.chapter!==chapter || savedScroll.progress!==pos.progress)) {
  savedScroll={chapter,progress:pos.progress};
  event('position',{...savedScroll,page,pages,title:book.chapters[chapter].title});
 }
}
function showScrolling(index, progress, fragment) {
 if (!flow) {
  frame.hidden=true;
  flow=createScrollingBook({chapters:book.chapters,url:chapterURL,
   prepare(doc,entry) { prepareChapter(doc,entry,true); },
   style:doc=>applyPrefs(doc,true),onPosition:scrollPosition,inset:scrollInsets,
   onError:(entry,error)=>{speech?.moved();event('error',{path:entry.path,message:error.message||''});},
   guided,blocked,manualMove:()=>speech.reposition(),guide:height=>guide.fixed(height),settled
  });
 }
 document.getElementById('hint').hidden=true;
 chapter=index; requestedProgress=progress; ready=false;
 flow.seek(index,progress,fragment);
 guide.fixed();
}
const guide=createLineGuide({
 scrollReader:()=>flow,manualMove:()=>speech.reposition(),resume:()=>{if(speech.paused)speech.toggle();},
 reader:()=>({frame:flow?flow.activeFrame():frame,fontSize:prefs.size||20,ready,chapter,enabled:guided(),speechActive:!!speech?.active,speaking:!!speech?.playing,rtl:!!book?.rtl}),
 revealSpread(x, spoken=false) {
  const width=frame.clientWidth, physical=x+frame.contentWindow.scrollX;
  const target=Math.max(0,Math.min(pages-1,Math.floor((book.rtl?width-physical:physical)/width)));
  if(target===page)return false;
  if(spoken && target===page+1)readingProgress?.advance(chapter,pages);
  scrollPage(target,true,true);return true;
 }
});
speech=createReadAloud({
 context(preferred) {
  const target=flow?(preferred??flow.locator().chapter):chapter;
  const current=flow?flow.frameFor(target):frame, hidden=document.body.classList.contains('controls-hidden');
  return {frame:current,ready:!!current&&ready&&!animating&&!blocked(),chapter:target,count:book?.chapters.length,
   language:book?.language,progress:book?locator().progress:0,
   columns:flow?1:columnCount(prefs.columns,innerWidth,innerHeight),
   top:hidden?0:document.getElementById('toolbar').getBoundingClientRect().bottom,
   bottom:hidden?innerHeight:document.getElementById('footer').getBoundingClientRect().top};
 },
 guidePosition:()=>guide.readingPosition(),settleSpeech:()=>flow?.settleSpeech(),
 showChapter(index) {
  if(!flow && index===chapter+1 && page===pages-1)readingProgress?.advance(chapter,pages);
  show(index,0,'',0,true);
 },
 follow:range=>guide.follow(range),
 guideChanged(){if(book){flow?.updatePadding();guide.refresh();}},send:event,
 failed(){event('speech-error');}
});
function readingClock(){
 if(ready && !document.hidden && !settingsVisible && document.getElementById('contents-panel').hidden)readingProgress?.start();
 else readingProgress?.pause();
}
document.addEventListener('visibilitychange',()=>{
 if(document.hidden){if(speech.playing)speech.stop(true);flow?.flush();}
 readingClock();
});
function report(){speech.queue();positionChrome();guide.refresh();readingClock();event('position',{chapter,page,pages,title:book.chapters[chapter].title,progress:pages>1?page/(pages-1):0})}
// '#rrggbb' as the 'r,g,b' list an rgba() over a custom property takes.
function channels(hex){return [1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)).join(',')}
function settings(){if(prefs.theme===3){const hex=n=>'#'+((n>>>0)&0xffffff).toString(16).padStart(6,'0');return{bg:hex(prefs.paper??0xf4ead6),fg:hex(prefs.ink??0x30343b)}}const dark=prefs.theme===2,sepia=prefs.theme===1;return {bg:dark?'#202326':sepia?'#f1e6cf':'#fafafa',fg:dark?'#e6e3dd':sepia?'#493f30':'#25272b'}}
// Keep keyboard focus in the stable shell before replacing a focused chapter.
// On web-dom, removing its iframe otherwise sends focus to the outer app document.
// Transfer synchronously and only from that chapter: an async load must never steal
// focus back from reader controls or another field in the surrounding app.
function releaseChapterFocus(el){
 if(document.hasFocus()&&document.activeElement===el)document.body.focus({preventScroll:true});
}
// Use the full reading viewport in CSS pixels so rotation, unfolding and window
// resizing follow the same rule. A spread needs room across both axes; a tall
// portrait tablet stays single, while a nearly square unfolded screen can spread.
function columnCount(mode, width, height) {
 if (mode === 1 || width < 640) return 1;
 if (mode === 2) return 2;
 return height >= 480 && width / height >= 0.8 ? 2 : 1;
}
// The reading preferences as the chapter's own styles: written when a chapter loads, and again
// in place when they change, so a change shows on the page without reloading the chapter.
function applyPrefs(doc,scrolling=false){
 const width=scrolling?innerWidth:frame.clientWidth,height=scrolling?innerHeight:frame.clientHeight;
 const colors=settings(),root=document.documentElement.style;root.setProperty('--paper',colors.bg);root.setProperty('--ink',colors.fg);
 // The channels too: the chrome's tints are rgba() over them, which every WebKit draws, where
 // color-mix() left the toolbar and footer with no background before Safari 16.2.
 root.setProperty('--paper-rgb',channels(colors.bg));root.setProperty('--ink-rgb',channels(colors.fg));document.body.style.background=colors.bg;
 const cols=scrolling?1:columnCount(prefs.columns,width,height),gap=Math.max(12,prefs.margin||24),font=FONTS[prefs.font||0]||FONTS[0];
 const insets=safeArea(),[safeTop,safeRight,safeBottom,safeLeft]=insets;
 measuredInsets=insets.join(',');
 // The space between successive pages must equal their two outer margins
 // combined so a page turn still advances exactly one viewport.
 const left=Math.max(gap,safeLeft),right=Math.max(gap,safeRight),columnGap=left+right;
 // An explicit column width: iOS 18's WebKit lays out no columns at all for a column-count of 1
 // with an auto width, so a chapter ran down past the page instead of across pages.
 const colWidth=Math.max(1,Math.floor(width/cols-columnGap));
 // Fixed control-height guesses miss iOS safe areas and wrapped/localized chrome.
 // Measure even while controls are hidden: opacity/transform leave their layout size
 // intact, so revealing them never covers text or changes the current page.
 // The vertical margin is a share of the page's height above and below the text (0.25 leaves
 // the middle half; the bars cover what they overlap until hidden), never less than the safe areas.
 measuredChrome=chromeSize().join(',');
 const vertical=Math.min(0.25,Math.max(0,prefs.vertical_margin??0.15)),margin=vertical*height;
 const topInset=Math.round(Math.max(safeTop,margin)),bottomInset=Math.round(Math.max(safeBottom,margin));
 doc.documentElement.style.cssText=`--USER__fontSize:${prefs.size||20}px;--USER__fontFamily:${font};--USER__fontOverride:readium-font-on;--USER__advancedSettings:readium-advanced-on;--USER__lineHeight:${prefs.line||1.6};--USER__colCount:${cols};--USER__textAlign:${prefs.justified?"justify":"start"};--USER__bodyHyphens:${prefs.hyphenation===false?"none":"auto"};--USER__backgroundColor:${colors.bg};--USER__textColor:${colors.fg};`;
 // `overflow-wrap:anywhere`: a run with no break in it (Alice's asterisms are stars joined by
 // non-breaking spaces) breaks inside its column instead of running past it. Spilled across the
 // column gap, it stood outside the margins on a page of its own, and the scroll width counted
 // that page: a phone ended the chapter on a nearly blank page. The chapter's last paragraph
 // keeps no space after it for the same reason: WebKit can push that margin, alone, into a new
 // column, and the chapter ended on a blank page.
 if(scrolling) {
  const root=doc.documentElement.style;
  for(const [unit,extent] of [['h',height],['min',Math.min(width,height)],['max',Math.max(width,height)]]) {
   root.setProperty('--stanza-v'+unit,extent/100+'px');
  }
 }
 if(!doc.stanzaPrefs){doc.stanzaPrefs=doc.createElement('style');doc.head.append(doc.stanzaPrefs)}
 const geometry=scrolling
  ? `height:auto!important;min-height:0!important;max-height:none!important;width:100%!important;padding:0 ${right}px 0 ${left}px!important;columns:auto!important;overflow:hidden!important;`
  : `height:${height}px!important;min-height:${height}px!important;max-height:${height}px!important;width:${width}px!important;min-width:${width}px!important;max-width:${width}px!important;box-sizing:border-box!important;padding:${topInset}px ${right}px ${bottomInset}px ${left}px!important;margin:0!important;column-count:${cols}!important;column-gap:${columnGap}px!important;column-width:${colWidth}px!important;column-fill:auto!important;overflow:hidden!important;`;
 doc.stanzaPrefs.textContent=`html:root{${geometry}box-sizing:border-box!important;margin:0!important;background:${colors.bg}!important;color:${colors.fg}!important}body{${scrolling?'display:flow-root!important;height:auto!important;min-height:0!important;max-height:none!important;':''}margin:0!important;padding:0!important;max-width:none!important;min-width:0!important;overflow-wrap:anywhere!important;font-family:${font}!important;font-size:${prefs.size||20}px!important;line-height:${prefs.line||1.6}!important;background:transparent!important;color:inherit!important}p{line-height:inherit!important;text-align:${prefs.justified?"justify":"start"}!important;hyphens:${prefs.hyphenation===false?"none":"auto"}!important;-webkit-hyphens:${prefs.hyphenation===false?"none":"auto"}!important;margin-block-end:${prefs.paragraph_spacing??0.6}em!important}body>:last-child,body>:last-child>:last-child,body>:last-child>:last-child>:last-child{margin-block-end:0!important}img,svg{max-width:100%!important;max-height:${Math.max(1,height-topInset-bottomInset-(prefs.size||20)*(prefs.line||1.6))}px!important;object-fit:contain}${scrolling?'body::after{content:"";display:block;height:.65em}':''}a{color:inherit}*{animation:none!important;transition:none!important}`;
}
// Count the chapter's pages at the current styles and turn to the one at `progress` (or the
// fragment's). A restyle measures again, so the previous last-spread marker goes first.
function paginate(n,progress,fragment='',outgoing=null,direction=0){
 if(n!==serial)return;const d=frame.contentDocument,w=frame.contentWindow,width=frame.clientWidth;d.stanzaEnd?.remove();pages=Math.max(1,Math.ceil((d.documentElement.scrollWidth-1)/width));reserveLastSpread(d,width,pages,book.rtl);page=Math.max(0,Math.min(pages-1,Math.round(progress*(pages-1))));if(fragment){const el=d.getElementById(decodeURIComponent(fragment));if(el)page=Math.floor((el.getBoundingClientRect().left+Math.abs(w.scrollX))/width)}w.scrollTo({left:(book.rtl?-1:1)*page*width,behavior:'instant'});if(outgoing){slideChapters(outgoing,direction,report)}else{ready=true;report()}
}
// Lay out once the chapter's fonts and images are in (or after a bounded wait).
function settled(d,f){
 Promise.all([Promise.race([d.fonts?.ready,new Promise(r=>setTimeout(r,1500))]),...[...d.images].map(i=>i.complete?Promise.resolve():new Promise(r=>{i.onload=r;i.onerror=r;setTimeout(r,1500)}))]).then(()=>{let done=false;const once=()=>{if(!done){done=true;f()}};requestAnimationFrame(once);setTimeout(once,100)});
}
// Restyle the chapter on show in place, keeping the reading position. False while there is
// none to restyle (no book, or a chapter still loading), so the caller loads it afresh.
function restyle(){
 const d=frame.contentDocument;if(!book||!loaded||d!==loaded)return false;
 guide.suspend();readingProgress?.pause();
 const progress=pages>1?page/(pages-1):0;cancelMotion();ready=false;const n=++serial;
 frame.style.height=Math.max(1,innerHeight)+'px';frame.style.width=Math.max(1,innerWidth)+'px';document.body.style.height=Math.max(1,innerHeight)+'px';
 applyPrefs(d);settled(d,()=>paginate(n,progress));return true;
}
async function show(index,progress=0,fragment='',direction=0,fromSpeech=false){
 if(!book)return;
 if(!fromSpeech)speech.reposition();
 if(prefs.columns===3) {
  readingProgress?.pause();cancelMotion();
  if(!flow){++serial;guide.suspend(true);releaseChapterFocus(frame);releaseResources(frame);loaded=null;}
  showScrolling(Math.max(0,Math.min(index,book.chapters.length-1)),progress,fragment);return;
 }
 stopFlow();guide.suspend(true,direction<0);readingProgress?.pause();requestedProgress=progress;releaseChapterFocus(frame);cancelMotion();ready=false;loaded=null;document.getElementById('bookmark').disabled=true;document.getElementById('chapter-progress').disabled=true;
 let outgoing=null;
 if(direction){outgoing=frame;outgoing.id='book-outgoing';outgoing.style.pointerEvents='none';frame=outgoing.cloneNode(false);frame.removeAttribute('src');frame.id='book';frame.style.pointerEvents='';frame.hidden=true;outgoing.after(frame)}else releaseResources(frame)
 // Some Android WebViews retain a zero initial vh while their native view grows.
 // Read the current viewport and assign pixels before laying out the nested document.
 frame.style.height=Math.max(1,innerHeight)+'px';frame.style.width=Math.max(1,innerWidth)+'px';document.body.style.height=Math.max(1,innerHeight)+'px';
 chapter=Math.max(0,Math.min(index,book.chapters.length-1));const entry=book.chapters[chapter];
 const n=++serial,target=chapterURL(entry);
 frame.onload=()=>{if(n!==serial)return;
 try {
 const doc=frame.contentDocument;if(!doc?.body||doc.URL!==target)return;
 prepareChapter(doc,entry,false);loaded=doc;
 settled(doc,()=>paginate(n,progress,fragment,outgoing,direction));
 }catch(error){if(n===serial){speech.moved();event('error',{path:entry.path,message:error.message||''});}}
 };frame.hidden=false;document.getElementById('hint').hidden=true;frame.src=target;
}
function prepareChapter(doc,entry,scrolling){
 if(!doc.documentElement.lang && !doc.documentElement.getAttribute('xml:lang'))doc.documentElement.lang=book.language||'';
 if(scrolling)fixChapterViewport(doc);
 const head=doc.head;
 const add=(content,first=false)=>{const el=doc.createElement('style');el.textContent=content;first?head.prepend(el):head.append(el)};
 add(FONT_FACES,true); add(window.stanzaCSS.before,true); if(!doc.querySelector('link[rel=stylesheet]'))add(window.stanzaCSS.default); add(window.stanzaCSS.after);
 applyPrefs(doc,scrolling);
 gestures(doc,entry,scrolling);if(!scrolling)guide.track(doc);
}
// WebKit requires sandbox allow-scripts even for parent-installed event listeners.
// EPUB scripts and event attributes are removed; the document CSP denies every script source.
// Reader chrome and gestures belong to the trusted shell, never the EPUB document.
let bookmarks=[], previousPosition=null, panelMode="contents";
let labels={}, controls=true, animating=false, motionToken=0, motionFrame=0, motionTimer=0;
const reduceMotion=()=>matchMedia('(prefers-reduced-motion: reduce)').matches;
function chrome(visible){
 controls=visible;document.body.classList.toggle('controls-hidden',!visible);
 for(const id of ['toolbar','footer']){const el=document.getElementById(id);el.inert=!visible;el.setAttribute('aria-hidden',String(!visible))}
 document.getElementById('gesture-hint').hidden=true;
 if(ready)guide.refresh();
}
function readerLabels(value={}){
 labels=value;
 document.documentElement.lang=labels.locale;
 document.documentElement.dir=/^(ar|fa|he|ur)(-|$)/i.test(labels.locale||'')?'rtl':'ltr';
 document.getElementById("hint").textContent=labels.appTitle||"";
 document.getElementById("appearance").textContent=labels.appearanceGlyph||"";
 for(const [id,key] of [['line-guide','lineGuide'],['close-reader','close'],['contents','contents'],['appearance','appearance'],['previous-page','previous'],['next-page','next']]){
  const el=document.getElementById(id);el.setAttribute('aria-label',labels[key]);el.title=labels[key];
 }
 document.getElementById('close-label').textContent=labels.close;
 document.getElementById('contents-title').textContent=labels.contents;
 document.getElementById('contents-done').textContent=labels.done;
 document.getElementById('gesture-hint').textContent=labels.hint;
 for(const [id,key] of [['contents-tab','contents'],['bookmarks-tab','bookmarks'],['contents-empty','contentsEmpty'],['bookmarks-empty','bookmarksEmpty']])document.getElementById(id).textContent=labels[key]||'';
 const back=document.getElementById('return-position');back.title=labels.returnPosition||'';back.setAttribute('aria-label',back.title);
 for(const [id,key] of [['contents-search','contentsSearch'],['chapter-progress','chapterPosition']])document.getElementById(id).setAttribute('aria-label',labels[key]||'');
 document.getElementById('contents-search').placeholder=labels.contentsSearch||'';
 document.getElementById('chapter-progress').dir='ltr';
}
function renderContents(){
 const list=document.getElementById('contents-list');list.replaceChildren();
 book.toc.forEach((entry,index)=>{const button=document.createElement('button');button.textContent=entry.title;button.dataset.index=index;
  button.onclick=()=>{closeContents(true);window.stanza.jump(index)};list.append(button);
 });
 document.getElementById('book-title').textContent=book.title;
 frame.title=book.title;filterContents();
}
function locator(){if(flow){const {chapter,progress}=flow.locator();return {chapter,progress}}return {chapter,progress:ready?(pages>1?page/(pages-1):0):requestedProgress}}
function percent(value){return new Intl.NumberFormat(labels.locale,{style:'percent',maximumFractionDigits:0}).format(value)}
function chapterPercent(value){return (labels.chapterPercent||'').replace('{percent}',percent(value))}
function rememberPosition(){previousPosition=locator();document.getElementById('return-position').hidden=false}
function jumpPosition(target){if(!ready||animating)return;rememberPosition();show(target.chapter,target.progress)}
function currentBookmark(){if(flow){const pos=locator();const height=flow.activeFrame()?.offsetHeight||1;return bookmarks.find(b=>b.chapter===pos.chapter&&Math.abs(b.progress-pos.progress)*height<(prefs.size||20))}return bookmarks.find(b=>b.chapter===chapter&&Math.round(b.progress*(pages-1))===page)}
function bookmarkChrome(){
 const button=document.getElementById('bookmark'),saved=currentBookmark();
 button.disabled=!ready;button.setAttribute('aria-pressed',String(Boolean(saved)));
 button.title=saved?labels.bookmarkRemove:labels.bookmarkAdd;button.setAttribute('aria-label',button.title||'');
}
function filterContents(){
 const needle=document.getElementById('contents-search').value.toLocaleLowerCase(labels.locale);
 let matches=0;document.querySelectorAll('#contents-list button').forEach(button=>{button.hidden=!button.textContent.toLocaleLowerCase(labels.locale).includes(needle);if(!button.hidden)matches++});
 document.getElementById('contents-empty').hidden=panelMode!=='contents'||matches>0;
}
function renderBookmarks(){
 const list=document.getElementById('bookmarks-list');list.replaceChildren();
 for(const mark of bookmarks){
  const row=document.createElement('div');row.className='bookmark-row';
  const jump=document.createElement('button');jump.className='bookmark-jump';
  const title=document.createElement('strong');title.textContent=mark.title;
  const subtitle=document.createElement('small');subtitle.textContent=chapterPercent(mark.progress);
  jump.append(title,subtitle);jump.onclick=()=>{closeContents(true);jumpPosition(mark)};
  const remove=document.createElement('button');remove.innerHTML='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 7 10 10M17 7 7 17"/></svg>';remove.title=labels.bookmarkRemove||'';remove.setAttribute('aria-label',remove.title);
  remove.onclick=()=>event('bookmark',{remove:mark.id});row.append(jump,remove);list.append(row);
 }
 document.getElementById('bookmarks-empty').hidden=panelMode!=='bookmarks'||bookmarks.length>0;
 bookmarkChrome();
}
function contentsMode(mode){
 panelMode=mode;const contents=mode==='contents';
 document.getElementById('contents-tab').setAttribute('aria-pressed',String(contents));
 document.getElementById('bookmarks-tab').setAttribute('aria-pressed',String(!contents));
 document.getElementById('contents-search').hidden=!contents;document.getElementById('contents-list').hidden=!contents;
 document.getElementById('bookmarks-list').hidden=contents;filterContents();renderBookmarks();
}
function closeContents(reading=false){
 document.getElementById('contents-panel').hidden=true;document.getElementById('scroll-book').inert=false;frame.inert=false;guide.refresh();readingClock();
 for(const id of ['toolbar','footer'])document.getElementById(id).inert=!controls;
 (reading?document.body:document.getElementById('contents')).focus({preventScroll:true});
}
function positionChrome(){
 bookmarkChrome();
 if(readingProgress){
  const {fraction,minutes}=readingProgress.estimate(chapter,page,pages,flow?locator().progress:undefined);
  const displayed=fraction===1?1:Math.min(.99,fraction);
  document.getElementById('book-percent').textContent=(labels.bookPercent||'').replace('{percent}',percent(displayed));
  const number=new Intl.NumberFormat(labels.locale);
  let eta=labels.estimating;
  if(minutes!==null)eta=minutes<60?(labels.minutesLeft||'').replace('{minutes}',number.format(minutes)):
   (labels.hoursLeft||'').replace('{hours}',number.format(Math.floor(minutes/60))).replace('{minutes}',number.format(minutes%60));
  document.getElementById('time-left').textContent=eta||'';
 }
 const slider=document.getElementById('chapter-progress'),value=locator().progress;
 slider.disabled=!ready||(!flow&&pages<=1);slider.value=Math.round(value*1000);slider.setAttribute('aria-valuetext',chapterPercent(value));
 document.getElementById('chapter-percent').textContent=percent(value);
 const chapterTitle=document.getElementById('chapter-title');chapterTitle.textContent=book.chapters[chapter].title;chapterTitle.title=chapterTitle.textContent;
 document.getElementById('reading-position').textContent=(labels.position||'').replace(/\{(chapter|chapters|page|pages)\}/g,(_,key)=>new Intl.NumberFormat(labels.locale).format({chapter:chapter+1,chapters:book.chapters.length,page:page+1,pages}[key]));
 document.getElementById('previous-page').disabled=chapter===0&&(flow?value<=0:page===0);
 document.getElementById('next-page').disabled=chapter===book.chapters.length-1&&(flow?value>=1:page===pages-1);
 document.querySelectorAll('#contents-list button').forEach(button=>button.setAttribute('aria-current',String(book.toc[Number(button.dataset.index)].path.split('#')[0]===book.chapters[chapter].path)));
}
function cancelMotion(){
 ++motionToken;cancelAnimationFrame(motionFrame);clearTimeout(motionTimer);animating=false;
 document.querySelectorAll('#book-outgoing').forEach(el=>{releaseChapterFocus(el);el.getAnimations().forEach(a=>a.cancel());releaseResources(el);el.remove()});
 frame.getAnimations().forEach(a=>a.cancel());frame.style.transform='';
}
function slideChapters(old,direction,done){
 const token=motionToken;animating=true;ready=false;
 const width=frame.clientWidth,sign=direction*(book.rtl?-1:1),duration=reduceMotion()?0:260;
 const outgoing=old.animate([{transform:'translateX(0)'},{transform:`translateX(${-sign*width}px)`}],{duration,easing:'cubic-bezier(.22,.7,.25,1)',fill:'forwards'});
 const incoming=frame.animate([{transform:`translateX(${sign*width}px)`},{transform:'translateX(0)'}],{duration,easing:'cubic-bezier(.22,.7,.25,1)',fill:'forwards'});
 let finished=false;const finish=()=>{if(finished||token!==motionToken)return;finished=true;clearTimeout(motionTimer);releaseChapterFocus(old);releaseResources(old);old.remove();incoming.cancel();outgoing.cancel();animating=false;ready=true;done()};
 incoming.finished.then(finish,()=>{});motionTimer=setTimeout(finish,duration+180);
}
function scrollPage(target,commit,keepGuide=false){
 guide.suspend(target!==page&&!keepGuide,target<page);readingProgress?.pause();cancelMotion();const token=motionToken,w=frame.contentWindow,start=w.scrollX,end=(book.rtl?-1:1)*target*frame.clientWidth;
 const duration=reduceMotion()?0:240,began=performance.now();animating=true;ready=false;
 let finished=false;const finish=()=>{if(finished||token!==motionToken)return;finished=true;cancelAnimationFrame(motionFrame);clearTimeout(motionTimer);w.scrollTo({left:end,behavior:'instant'});page=target;animating=false;ready=true;if(commit)report();else{guide.refresh();readingClock()}};
 if(!duration||Math.abs(start-end)<1){finish();return}
 const step=now=>{if(token!==motionToken)return;const t=Math.min(1,(now-began)/duration),e=1-Math.pow(1-t,3);w.scrollTo({left:start+(end-start)*e,behavior:'instant'});if(t<1)motionFrame=requestAnimationFrame(step);else finish()};
 motionFrame=requestAnimationFrame(step);motionTimer=setTimeout(finish,duration+180);
}
function turn(delta){
 if(!book||!ready||animating)return false;
 speech.reposition();
 if(flow){const [top,bottom]=scrollInsets();flow.by(delta*Math.max(1,innerHeight-top-bottom));return true}
 const next=page+delta;
 if(delta===1&&(next<pages||chapter+1<book.chapters.length))readingProgress?.advance(chapter,pages);
 if(next<0){if(chapter>0)show(chapter-1,1,'',-1);else scrollPage(page,false)}
 else if(next>=pages){if(chapter+1<book.chapters.length)show(chapter+1,0,'',1);else scrollPage(page,false)}
 else scrollPage(next,true);
 return true;
}
function key(e){
 if(e.defaultPrevented)return;
 const panel=document.getElementById('contents-panel');
 if(!panel.hidden){
  if(e.key==='Escape'){e.preventDefault();closeContents()}
  if(e.key==='Tab'){
   const targets=[...panel.querySelectorAll('button,input')].filter(el=>!el.hidden&&!el.disabled&&el.getClientRects().length);
   const first=targets[0],last=targets.at(-1);
   if(e.shiftKey&&document.activeElement===first){e.preventDefault();last?.focus()}
   else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first?.focus()}
  }
  return;
 }
 if(/INPUT|TEXTAREA|SELECT|BUTTON/.test(e.target.tagName)||e.target.isContentEditable||e.ctrlKey||e.metaKey||e.altKey)return;
 if(e.key==='Escape'){e.preventDefault();if(!controls){chrome(true)}else event('close');return}
 if((e.key==='Home'||e.key==='End')&&ready&&!animating){e.preventDefault();speech.reposition();rememberPosition();if(flow)flow.seek(chapter,e.key==='Home'?0:1);else scrollPage(e.key==='Home'?0:pages-1,true);return}
 if(flow&&(e.key==='ArrowDown'||e.key==='ArrowUp')){e.preventDefault();speech.reposition();flow.by((e.key==='ArrowDown'?1:-1)*(prefs.size||20)*(prefs.line||1.6));return}
 let delta=0;if(e.key==='ArrowRight')delta=book?.rtl?-1:1;if(e.key==='ArrowLeft')delta=book?.rtl?1:-1;
 if(e.key==='PageDown'||e.key===' ')delta=e.shiftKey?-1:1;if(e.key==='PageUp')delta=-1;
 if(delta){e.preventDefault();turn(delta)}
}

function gestures(d,entry,scrolling){
 let pointer=null,suppressClickUntil=0;
 d.documentElement.style.touchAction='pan-y';
 const selected=()=>{const selection=d.getSelection();return Boolean(selection&&selection.rangeCount&&!selection.isCollapsed)};
 const restore=()=>{frame.style.transform='';scrollPage(page,false)};
 if(!scrolling){
 d.addEventListener('pointerdown',e=>{
  if(e.pointerType==='mouse'||e.isPrimary===false||!ready||animating)return;
  pointer={id:e.pointerId,x:e.clientX,y:e.clientY,time:performance.now(),scroll:frame.contentWindow.scrollX,drag:false};
 });
 d.addEventListener('pointermove',e=>{
  if(!pointer||pointer.id!==e.pointerId)return;
  const dx=e.clientX-pointer.x,dy=e.clientY-pointer.y;
  if(!pointer.drag&&Math.abs(dy)>Math.abs(dx)&&Math.abs(dy)>12){pointer=null;return}
  if(!pointer.drag&&Math.abs(dx)>10&&Math.abs(dx)>Math.abs(dy)&&!selected()){
   pointer.drag=true;speech.reposition();guide.suspend();try{d.documentElement.setPointerCapture(e.pointerId)}catch{}
  }
  if(pointer.drag){e.preventDefault();const logical=-dx*(book.rtl?-1:1),target=pointer.scroll-dx;
   if((logical>0&&page===pages-1)||(logical<0&&page===0)){frame.style.transform=`translateX(${dx*.3}px)`}
   else frame.contentWindow.scrollTo({left:target,behavior:'instant'});
  }
 },{passive:false});
 d.addEventListener('pointerup',e=>{
  if(!pointer||pointer.id!==e.pointerId)return;const p=pointer;pointer=null;
  if(!p.drag)return;
  suppressClickUntil=performance.now()+450;const dx=e.clientX-p.x,elapsed=performance.now()-p.time;
  if(Math.abs(dx)>45||(Math.abs(dx)>20&&elapsed<200)){
   frame.style.transform='';turn((dx<0?1:-1)*(book.rtl?-1:1));
  }else restore();
 });
 d.addEventListener('pointercancel',()=>{if(pointer?.drag){suppressClickUntil=performance.now()+450;restore()}pointer=null});
 }
 d.addEventListener('click',e=>{
  if(performance.now()<suppressClickUntil){e.preventDefault();return}
  const a=e.target.closest?.('a[href]');
  if(a){e.preventDefault();const h=a.getAttribute('href'),p=path(entry.path,h);
   if(p){const [file,frag]=p.split('#'),i=book.chapters.findIndex(c=>c.path===file);if(i>=0){rememberPosition();show(i,0,frag||'')}}
   else if(/^https?:/.test(h))event('link',{url:h});return;
  }
  if(selected()||e.target.closest?.('button,input,textarea,select,audio,video'))return;
  if(scrolling){chrome(!controls);return}
  const fraction=e.clientX/frame.clientWidth;
  // "Left tap advances" turns the left edge into a second forward zone for one-handed reading.
  if(fraction<.25)turn(prefs.left_tap_advances||book.rtl?1:-1);else if(fraction>.75)turn(book.rtl?-1:1);else chrome(!controls);
 });
 let wheelX=0,wheelY=0,wheelLast=0,wheelFired=false;
 if(!scrolling)d.addEventListener('wheel',e=>{
  const now=performance.now();if(now-wheelLast>240){wheelX=0;wheelY=0;wheelFired=false}wheelLast=now;
  if(e.ctrlKey||e.metaKey||e.target.closest?.('input,textarea,select'))return;
  const scale=e.deltaMode===1?16:e.deltaMode===2?frame.clientWidth:1;
  wheelX+=e.deltaX*scale;wheelY+=e.deltaY*scale;
  if(Math.abs(e.deltaX)>Math.abs(e.deltaY))e.preventDefault();
  if(!wheelFired&&Math.abs(wheelX)>70&&Math.abs(wheelX)>Math.abs(wheelY)*1.5){
   wheelFired=true;turn((wheelX>0?1:-1)*(book.rtl?-1:1));
  }
 },{passive:false});
 d.addEventListener('keydown',key);
}
document.addEventListener('keydown',key);
document.getElementById('close-reader').onclick=()=>{speech.moved();flow?.flush();stopFlow();++serial;releaseResources(frame);cancelMotion();event('close')};
window.addEventListener('pagehide',()=>{speech.moved();flow?.flush();stopFlow();guide.suspend(true);readingProgress?.pause();++serial;releaseResources(frame);cancelMotion()});
document.getElementById('appearance').onclick=()=>event('settings');
document.getElementById('contents').onclick=()=>{
 if(speech.playing)speech.stop(true);
 document.getElementById('contents-panel').hidden=false;document.getElementById('scroll-book').inert=true;frame.inert=true;guide.suspend();readingClock();
 for(const id of ['toolbar','footer'])document.getElementById(id).inert=true;
 contentsMode(panelMode);document.getElementById('contents-done').focus();
};
document.getElementById('contents-done').onclick=()=>closeContents();
document.getElementById('contents-tab').onclick=()=>contentsMode('contents');
document.getElementById('bookmarks-tab').onclick=()=>contentsMode('bookmarks');
document.getElementById('contents-search').oninput=filterContents;
document.getElementById('bookmark').onclick=()=>{if(!ready||animating)return;const saved=currentBookmark();event('bookmark',saved?{remove:saved.id}:locator())};
document.getElementById('chapter-progress').oninput=e=>{const value=Number(e.target.value)/1000;document.getElementById('chapter-percent').textContent=percent(value);e.target.setAttribute('aria-valuetext',chapterPercent(value))};
document.getElementById('chapter-progress').onchange=e=>{if(!ready||animating)return;speech.reposition();rememberPosition();const p=Number(e.target.value)/1000;if(flow)flow.seek(chapter,p);else scrollPage(Math.round(p*(pages-1)),true)};
document.getElementById('return-position').onclick=()=>{if(!previousPosition||!ready||animating)return;const target=previousPosition;previousPosition=null;document.getElementById('return-position').hidden=true;document.body.focus({preventScroll:true});show(target.chapter,target.progress)};
document.getElementById('previous-page').onclick=()=>turn(-1);
document.getElementById('next-page').onclick=()=>turn(1);
window.stanza = {
 lineGuide:guide.api,
 speechResult:(request,kind,offset)=>speech.result(request,kind,offset),
 setSettingsVisible(visible) {
  if (settingsVisible === visible) return;
  if (visible) {if(speech.playing)speech.stop(true);flow?.flush();}
  settingsVisible=visible; readingClock();
 },
 load(data,options,position,translations,savedBookmarks=[]) {
  stopFlow(); ++serial; cancelMotion(); releaseResources(frame);
  speech.moved();speech.configure(options.speech,translations);
  ready=false; readerLabels(translations); chrome(true);
  book=data; prefs=options; readingProgress=createBookProgress(data.chapters);
  bookmarks=savedBookmarks; previousPosition=null; document.getElementById('return-position').hidden=true;
  renderBookmarks(); renderContents(); show(position?.chapter||0,position?.progress||0);
  return true;
 },
 refreshContent() {
  const pos=locator();
  stopFlow(); ++policyRevision; show(pos.chapter,pos.progress);
  return true;
 },
 goToChapter(index) { show(index); },
 next() { return turn(1); },
 previous() { return turn(-1); },
 configure(options) {
  // Changing only the voice speed preserves layout, the paused cursor, and the guide.
  const layoutChanged=Object.keys(options).some(key=>key!=='speech_rate' && key!=='speech' && options[key]!==prefs[key]);
  if (!layoutChanged) {
   const changed=prefs.speech_rate!==options.speech_rate;
   prefs=options;
   if (changed) speech.rateChanged();
   return;
  }
  speech.moved();
  const pos=locator();
  prefs=options;
  if (flow && prefs.columns===3) {
   flow.restyle(pos.chapter,pos.progress);
   guide.refresh();
  } else if (flow || prefs.columns===3 || !restyle()) {
   show(pos.chapter,pos.progress);
  }
 },
 bookmarks(rows) { bookmarks=rows; renderBookmarks(); },
 jump(index) {
  if (!ready || animating) return;
  const [file,fragment]=book.toc[index].path.split('#');
  const target=book.chapters.findIndex(c=>c.path===file);
  if (target>=0) { rememberPosition(); show(target,0,fragment); }
 },
 state() {
  const current=flow?flow.activeFrame():frame;
  return {ready,animating,controls,chapter,page,pages,speech:speech.state(),width:innerWidth,height:innerHeight,
   title:book?.title,text:current?.contentDocument?.body?.innerText?.slice(0,100)};
 }
};
let resizing;
// A native re-layout can raise resize with nothing changed (the window and chrome still measure as at
// the last pagination): skip, so a page turn in flight is not cancelled. Otherwise restyle the loaded
// chapter in place, as a settings change does; only a chapter still loading loads afresh.
function reflow(){clearTimeout(resizing);resizing=setTimeout(()=>{
 if(!book)return;
 if(flow){const pos=locator();flow.restyle(pos.chapter,pos.progress);guide.refresh();return}
 const w=Math.max(1,innerWidth)+'px',h=Math.max(1,innerHeight)+'px';
 if(frame.style.width===w&&frame.style.height===h&&safeArea().join(',')===measuredInsets){
  measuredChrome=chromeSize().join(',');guide.reposition();return;
 }
 if(!restyle())show(chapter,pages>1?page/(pages-1):0)
},150)}
window.addEventListener('resize',reflow);
// Safe-area changes and text wrapping can resize chrome without a window resize.
const chromeObserver=new ResizeObserver(()=>{if(book&&(chromeSize().join(',')!==measuredChrome||safeArea().join(',')!==measuredInsets))reflow()});
for(const id of ['toolbar','footer'])chromeObserver.observe(document.getElementById(id),{box:'border-box'});
// The host's navigation delegate (or browser load hook) must be installed first.
let tries=0;const start=setInterval(()=>{if(book||++tries>50){clearInterval(start);return}event('ready')},150);
})();
