// Run: cargo run --quiet --example export_book -- resource/assets/Alice.epub > /tmp/stanza-book.json
// PLAYWRIGHT_ROOT=/path/with/node_modules node --test tests/reader.mjs
import { test } from 'node:test';
import { installResourceFixture } from './reader-resources.mjs';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import path from 'node:path';
const { chromium, webkit } = createRequire(path.join(process.env.PLAYWRIGHT_ROOT || process.cwd(), 'anchor.cjs'))('playwright');
const root = path.resolve('resource/assets/reader');
const book = JSON.parse(await readFile(process.env.STANZA_TEST_BOOK || '/tmp/stanza-book.json', 'utf8'));
for (const engine of [chromium, webkit]) test(`${engine.name()}: cover, pagination, columns, restoration and script isolation`, async () => {
  const server = createServer(async (req,res) => {
    try {
      const name = req.url.split('?')[0] === '/' ? '/index.html' : req.url.split('?')[0];
      if (name.includes('..')) throw Error('path');
      const data = await readFile(root + name);
      res.setHeader('Content-Type', name.endsWith('.js') ? 'text/javascript' : name.endsWith('.css') ? 'text/css' : 'text/html');
      res.end(data);
    } catch { res.writeHead(404).end(); }
  });
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({viewport:{width:1100,height:760}});
    await installResourceFixture(page);
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.evaluate(book => fixtureLoad(book,{size:20,line:1.6,margin:24,theme:0,columns:1,font:0},{},{locale:'en', appTitle:'Reader fixture', loading:'Loading fixture', appearanceGlyph:'Aa', close:'Library fixture', appearance:'Settings fixture', done:'Done fixture', hint:'Gesture fixture', previous:'Previous fixture', next:'Next fixture', contents:'Contents fixture', position:'{chapter}/{chapters} · {page}/{pages}'}),book);
    await page.waitForFunction(()=>stanza.state().ready);
    assert.equal(await page.evaluate(()=>document.querySelector('#book').contentDocument.querySelector('image').getAttribute('xlink:href').startsWith('blob:')),false);
    await page.evaluate(()=>stanza.next());
    await page.waitForFunction(()=>stanza.state().ready&&stanza.state().chapter===1);
    assert.match(await page.evaluate(()=>stanza.state().text),/Gutenberg/);
    assert.equal(await page.locator('iframe').count(),1);
    await page.evaluate(()=>stanza.goToChapter(2));
    await page.waitForFunction(()=>stanza.state().ready);
    const before = await page.evaluate(()=>stanza.state());
    assert.ok(before.pages>1);
    await page.evaluate(()=>stanza.next());
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),before.page+1);
    assert.ok(await page.evaluate(()=>Math.abs(document.querySelector('#book').contentWindow.scrollX)>100));
    await page.evaluate(()=>stanza.configure({size:24,line:1.7,margin:32,theme:2,columns:2,font:1}));
    await page.waitForFunction(()=>stanza.state().ready);
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.documentElement).columnCount),'2');
    await page.setViewportSize({width:390,height:700});
    await page.waitForTimeout(300);
    await page.waitForFunction(()=>stanza.state().ready);
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.documentElement).columnCount),'1');
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.documentElement).paddingLeft),'32px');
    // Rotate the mini and fold/unfold the phone with the same chapter open.
    await page.evaluate(()=>stanza.configure({size:24,line:1.7,margin:32,theme:2,columns:0,font:1}));
    for (const [width,height,columns] of [[768,1004,1],[1024,748,2],[344,850,1],[690,800,2],[850,344,1],[768,1004,1]]) {
      await page.setViewportSize({width,height});
      await page.waitForFunction(({width,height,columns})=>{
        const frame=document.querySelector('#book');
        return stanza.state().ready && frame.clientWidth===width && frame.clientHeight===height
          && getComputedStyle(frame.contentDocument.documentElement).columnCount===String(columns);
      },{width,height,columns});
      assert.equal(await page.evaluate(()=>stanza.state().chapter),2);
    }
    await page.evaluate(()=>stanza.configure({columns:2}));
    await page.waitForFunction(()=>stanza.state().ready && getComputedStyle(document.querySelector('#book').contentDocument.documentElement).columnCount==='2');
    await page.setViewportSize({width:390,height:700});
    await page.waitForFunction(()=>document.querySelector('#book').clientWidth===390 && stanza.state().ready);
    await page.evaluate(()=>stanza.configure({size:24,line:1.7,margin:32,theme:3,paper:0x102030,ink:0xefdecf,columns:1,font:1}));
    await page.waitForFunction(()=>stanza.state().ready);
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.documentElement).backgroundColor),'rgb(16, 32, 48)');
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.body).color),'rgb(239, 222, 207)');
    // Both offline faces, including real italics, must load into the chapter document.
    for(const [font,family] of [[6,'Stanza Literata'],[7,'Stanza Atkinson']]) {
      await page.evaluate(font=>stanza.configure({size:24,line:1.7,margin:32,theme:2,columns:1,font}),font);
      await page.waitForFunction(()=>stanza.state().ready);
      const faces=await page.evaluate(async family=>{
        const doc=document.querySelector('#book').contentDocument;
        const upright=await doc.fonts.load('400 18px "'+family+'"');
        const italic=await doc.fonts.load('italic 400 18px "'+family+'"');
        return [getComputedStyle(doc.body).fontFamily.includes(family),upright.length,italic.length];
      },family);
      assert.deepEqual(faces,[true,1,1]);
    }
    // A change while a chapter is on show restyles that chapter in place, and a burst of them
    // (a slider drag under the settings sheet) settles on the last one.
    await page.evaluate(()=>{document.querySelector('#book').contentDocument.stanzaMark=1});
    const restyled=await page.evaluate(()=>stanza.state().chapter);
    await page.evaluate(()=>{for(const size of [26,27,28])stanza.configure({size,line:1.7,margin:32,theme:3,paper:0x102030,ink:0xefdecf,columns:1,font:1})});
    await page.waitForFunction(()=>stanza.state().ready);
    assert.equal(await page.evaluate(()=>document.querySelector('#book').contentDocument.stanzaMark),1);
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.body).fontSize),'28px');
    assert.equal(await page.evaluate(()=>stanza.state().chapter),restyled);

    const stable=await page.evaluate(()=>stanza.state());
    await page.mouse.click(195,350);
    assert.equal(await page.evaluate(()=>stanza.state().controls),false);
    assert.equal(await page.evaluate(()=>stanza.state().height),stable.height);
    await page.mouse.click(370,350);
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),stable.page+1);
    const swipePage=await page.evaluate(()=>stanza.state().page);
    await page.evaluate(()=>{
      const d=document.querySelector('#book').contentDocument;
      for(const [type,x] of [['pointerdown',310],['pointermove',200],['pointerup',150]])
        d.body.dispatchEvent(new PointerEvent(type,{bubbles:true,cancelable:true,pointerId:7,isPrimary:true,pointerType:'touch',clientX:x,clientY:300}));
    });
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),swipePage+1);
    const cancelPage=await page.evaluate(()=>stanza.state().page);
    await page.evaluate(()=>{
      const d=document.querySelector('#book').contentDocument;
      for(const [type,x] of [['pointerdown',310],['pointermove',230],['pointercancel',230]])
        d.body.dispatchEvent(new PointerEvent(type,{bubbles:true,cancelable:true,pointerId:8,isPrimary:true,pointerType:'touch',clientX:x,clientY:300}));
    });
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),cancelPage);
    const wheelPage=await page.evaluate(()=>stanza.state().page);
    await page.evaluate(()=>{const d=document.querySelector('#book').contentDocument;d.body.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,deltaX:90}));d.body.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,deltaX:90}));});
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),wheelPage+1);
    await page.waitForTimeout(270);
    await page.evaluate(()=>document.querySelector('#book').contentDocument.body.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,deltaX:3,deltaY:140})));
    assert.equal(await page.evaluate(()=>stanza.state().page),wheelPage+1);
    await page.evaluate(()=>document.querySelector('#book').contentDocument.body.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'ArrowLeft'})));
    await page.waitForFunction(()=>stanza.state().ready&&!stanza.state().animating);
    assert.equal(await page.evaluate(()=>stanza.state().page),wheelPage);
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.evaluate(()=>stanza.next());
    assert.equal(await page.evaluate(()=>stanza.state().animating),false);
    const malicious=structuredClone(book), first=malicious.chapters[0].path;
    const dir=path.posix.dirname(first), style=p=>`${dir==='.'?'':dir+'/'}${p}`;
    malicious.assets[style('stanza-a.css')]={mime:'text/css',data:Buffer.from('@import url("stanza-b.css");').toString('base64')};
    malicious.assets[style('stanza-b.css')]={mime:'text/css',data:Buffer.from('p {letter-spacing:3px!important}').toString('base64')};
    malicious.assets[first].data=Buffer.from('<html><head><link rel=stylesheet href="stanza-a.css"></head><body><script>parent.compromised=true</script><p onclick="parent.compromised=true">Safe text</p><iframe src="https://invalid.test"></iframe></body></html>').toString('base64');
    await page.evaluate(b=>fixtureLoad(b,{size:20},{}),malicious);
    await page.waitForFunction(()=>stanza.state().ready);
    // CSP also blocks scripts if a future sanitizer change accidentally leaves one behind.
    await page.evaluate(()=>{const d=document.querySelector('#book').contentDocument;const s=d.createElement('script');s.textContent='parent.compromised=true';d.body.append(s);s.remove()});
    await page.waitForTimeout(50);
    assert.equal(await page.evaluate(()=>window.compromised),undefined);
    assert.equal(await page.evaluate(()=>getComputedStyle(document.querySelector('#book').contentDocument.querySelector('p')).letterSpacing),'3px');
    assert.equal(await page.evaluate(()=>document.querySelector('#book').contentDocument.querySelectorAll('script,iframe,[onclick]').length),0);
  } finally { await browser.close(); await new Promise(r=>server.close(r)); }
});


// Synthetic short chapters isolate focus handoff from pagination and book content.
// The outer iframe models day-piece-webview on web-dom; keys must follow real focus.
for (const engine of [chromium, webkit]) test(`${engine.name()}: nested reader retains keyboard focus across chapters`, async () => {
  const server = createServer(async (req, res) => {
    try {
      if (req.url === '/host') {
        res.setHeader('Content-Type', 'text/html');
        res.end('<input id="outside" aria-label="Host input fixture"><iframe id="reader" src="/index.html" style="display:block;width:900px;height:650px"></iframe>');
        return;
      }
      if (req.url.includes('..')) throw Error('path');
      res.setHeader('Content-Type', req.url.endsWith('.js') ? 'text/javascript' : 'text/html');
      res.end(await readFile(root + req.url));
    } catch { res.writeHead(404).end(); }
  });
  await new Promise(r => server.listen(0, '127.0.0.1', r));
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({viewport:{width:1100,height:800}});
    await installResourceFixture(page);
    await page.goto(`http://127.0.0.1:${server.address().port}/host`);
    const reader = page.frames().find(f => f.url().endsWith('/index.html'));
    const chapters = Array.from({length:4}, (_, i) => ({path:`chapter-${i}.html`,title:`Chapter fixture ${i}`}));
    const fixture = {title:'Focus fixture',language:'en',chapters,toc:chapters,assets:Object.fromEntries(chapters.map((c,i) => [c.path, {
      mime:'application/xhtml+xml',data:Buffer.from(`<html><body><h1>${c.title}</h1><p>Short chapter fixture.</p><a href="chapter-${(i+1)%4}.html#section">Section link fixture</a><p id="section">Section fixture</p></body></html>`).toString('base64')
    }]))};
    await reader.evaluate(b => fixtureLoad(b,{size:20},{},{locale:'en',appTitle:'Focus fixture',appearanceGlyph:'Aa',close:'Library fixture',appearance:'Settings fixture',done:'Done fixture',previous:'Previous fixture',next:'Next fixture',contents:'Contents fixture',position:'{chapter}/{chapters}'}),fixture);
    const settled = index => reader.waitForFunction(i => stanza.state().ready && !stanza.state().animating && stanza.state().chapter === i, index, {timeout:3000});
    await settled(0);
    assert.equal(await reader.evaluate(() => stanza.state().pages),1);
    // One initial click only: subsequent page turns must not need focus repair.
    await page.frameLocator('#reader').frameLocator('#book').locator('h1').click();
    for (const motion of ['no-preference','reduce']) {
      await page.emulateMedia({reducedMotion:motion});
      for (const index of [1,2,3]) { await page.keyboard.press('ArrowRight'); await settled(index); }
      for (const index of [2,1,0]) { await page.keyboard.press('ArrowLeft'); await settled(index); }
      await page.keyboard.press('PageDown'); await settled(1);
      await page.keyboard.press('PageUp'); await settled(0);
    }
    // Section links replace srcdoc in the same iframe, without a slide.
    await page.frameLocator('#reader').frameLocator('#book').locator('a').click();
    await settled(1);
    await page.keyboard.press('ArrowRight'); await settled(2);
    // Relayout can replace a chapter while the reader owns keyboard focus.
    await reader.evaluate(() => stanza.configure({size:22,columns:2}));
    await settled(2);
    await page.keyboard.press('ArrowLeft'); await settled(1);
    // Async chapter completion must not steal focus from the surrounding app.
    await page.emulateMedia({reducedMotion:'no-preference'});
    await page.keyboard.press('ArrowRight');
    await page.locator('#outside').focus();
    await settled(2);
    await page.keyboard.type('Host typing fixture');
    assert.equal(await page.locator('#outside').inputValue(),'Host typing fixture');
    await reader.evaluate(() => stanza.goToChapter(0));
    await settled(0);
    assert.equal(await page.locator('#outside').evaluate(el => el === document.activeElement),true);
  } finally { await browser.close(); await new Promise(r => server.close(r)); }
});

for (const engine of [chromium,webkit]) test(`${engine.name()}: sections load through relative URLs on demand, cancel and never create blobs`,async()=>{
 const server=createServer(async(req,res)=>{try{const name=req.url==='/'?'/index.html':req.url;if(name.includes('..'))throw Error();res.setHeader('Content-Type',name.endsWith('.js')?'text/javascript':'text/html');res.end(await readFile(root+name))}catch{res.writeHead(404).end()}});
 await new Promise(r=>server.listen(0,'127.0.0.1',r));
 const browser=await engine.launch();
 try{
  const page=await browser.newPage();await installResourceFixture(page);
  await page.addInitScript(()=>{
   const create=URL.createObjectURL.bind(URL),revoke=URL.revokeObjectURL.bind(URL);window.liveResourceUrls=new Set();
   URL.createObjectURL=blob=>{const u=create(blob);liveResourceUrls.add(u);return u};
   URL.revokeObjectURL=u=>{liveResourceUrls.delete(u);revoke(u)};
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  const chapters=Array.from({length:60},(_,i)=>({path:`part-${i}.xhtml`,title:`Synthetic section ${i}`}));
  const encode=s=>Buffer.from(s).toString('base64');
  const fixture={id:'lazy-fixture',title:'Lazy fixture',language:'en',chapters,toc:chapters,assets:{
   ...Object.fromEntries(chapters.map((c,i)=>[c.path,{mime:'application/xhtml+xml',data:encode(`<html><head><link rel="stylesheet" href="a.css"/></head><body><h1>Section ${i}</h1>${i===1?'<!--'+'x'.repeat(500000)+'-->':''}</body></html>`)}])),
   'a.css':{mime:'text/css',data:encode('@import url("b.css");h1{color:rgb(12,34,56)}')},
   'b.css':{mime:'text/css',data:encode('@import url("a.css");p{color:blue}')},
   'unused.bin':{mime:'application/octet-stream',data:encode('unused resource fixture')}
  }};
  await page.evaluate(b=>fixtureLoad(b,{size:20},{},{locale:'en',appTitle:'Fixture',position:'{chapter}'}),fixture);
  const settled=i=>page.waitForFunction(i=>stanza.state().ready&&stanza.state().chapter===i,i);
  await settled(0);
  assert.deepEqual(await page.evaluate(()=>[...new Set(fixtureRequests.map(r=>r.path))].sort()),['a.css','b.css','part-0.xhtml']);
  assert.equal(await page.evaluate(()=>liveResourceUrls.size),0);
  await page.evaluate(()=>stanza.goToChapter(1));await settled(1);
  assert.equal(await page.evaluate(()=>fixtureRequests.filter(r=>r.path==='part-1.xhtml').length),1);
  assert.equal(await page.evaluate(()=>liveResourceUrls.size),0);
  await page.evaluate(()=>{window.fixtureDelay=60;stanza.goToChapter(2)});
  await page.waitForFunction(()=>fixtureRequests.some(r=>r.path==='part-2.xhtml'));
  await page.evaluate(()=>stanza.goToChapter(3));await settled(3);
  await page.waitForTimeout(150);
  assert.equal(await page.evaluate(()=>stanza.state().chapter),3);
  assert.equal(await page.evaluate(()=>liveResourceUrls.size),0);
  assert.equal(await page.evaluate(()=>fixtureRequests.some(r=>r.path==='unused.bin'||r.path==='part-59.xhtml')),false);
  await page.evaluate(()=>document.getElementById('close-reader').click());
  assert.equal(await page.evaluate(()=>liveResourceUrls.size),0);
 }finally{await browser.close();await new Promise(r=>server.close(r))}
});

test('whole-book progress weights spine sizes and learns from recent forward turns', async () => {
  const {runInNewContext} = await import('node:vm');
  const make = runInNewContext((await readFile(root + '/book-progress.js', 'utf8')) + '\ncreateBookProgress');
  let clock = 0;
  const progress = make([{bytes:1000},{bytes:3000}], () => clock);
  const read = seconds => { progress.start(); clock += seconds * 1000; progress.advance(0,10); };
  assert.equal(progress.estimate(1,0,10).fraction, .25);
  assert.equal(progress.estimate(0,0,10).fraction, 0);
  for (const seconds of [1, 500, 120, 10, 10]) read(seconds);
  assert.equal(progress.estimate(0,0,10).minutes, null);
  read(10);
  // The 120-second dwell is also rejected relative to this reader's median.
  assert.equal(progress.estimate(0,0,10).minutes, 7);
  progress.start(); clock += 30000; progress.pause(); progress.advance(0,10);
  assert.equal(progress.estimate(1,0,10).minutes, 5);
  for (let i=0;i<12;i++) read(30);
  assert.equal(progress.estimate(1,0,10).minutes, 15);
  assert.equal(progress.estimate(1,9,10).minutes, 0);
  assert.equal(progress.estimate(1,9,10).fraction, 1);
});

for (const engine of [chromium, webkit]) test(engine.name() + ': reading guide, touch selection and book status', async () => {
  const server = createServer(async (req,res) => {
    const url = new URL(req.url,'http://localhost');
    const files = ['index.html','styles.js','reader.js','line-guide.js','book-progress.js'];
    const name = url.pathname.slice(1) || 'index.html';
    if (!files.includes(name)) { res.writeHead(404).end(); return; }
    res.setHeader('Content-Type',name.endsWith('.js') ? 'text/javascript' : 'text/html');
    res.end(await readFile(path.join(root,name)));
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const browser=await engine.launch();
  try {
    const page=await browser.newPage({hasTouch:true,viewport:{width:900,height:720}});
    await installResourceFixture(page);
    await page.goto('http://127.0.0.1:'+server.address().port);
    const lines=Array.from({length:65},(_,i)=>'<p id="r'+i+'">Text <em>for</em> line '+i+'</p>').join('');
    const html='<html><body>'+lines+'</body></html>';
    const asset={mime:'application/xhtml+xml',data:Buffer.from(html).toString('base64')};
    const chapters=[{title:'One',path:'a.xhtml',bytes:1000},{title:'Two',path:'b.xhtml',bytes:3000}];
    await page.evaluate(({chapters,asset})=>fixtureLoad({chapters,toc:chapters,assets:{'a.xhtml':asset,'b.xhtml':asset}},
      {columns:2,size:20,margin:32,line_guide:true},{},{locale:'en',bookPercent:'Book {percent}',estimating:'Learning fixture',minutesLeft:'Left {minutes}'}),{chapters,asset});
    const settled=()=>page.waitForFunction(()=>stanza.state().ready);
    await settled();
    const band=page.locator('#line-guide');
    assert.equal(await band.isVisible(),true);
    assert.equal(await page.locator('#time-left').innerText(),'Learning fixture');
    const points=await page.evaluate(()=>[...document.querySelector('#book').contentDocument.querySelectorAll('p')].map(p=>{
      const range=p.ownerDocument.createRange();range.selectNodeContents(p.firstChild);
      const r=range.getBoundingClientRect();return {id:p.id,x:r.left+r.width/2,y:r.top+r.height/2,top:r.top,bottom:r.bottom};
    }).filter(p=>p.x>0&&p.x<innerWidth&&p.y>90&&p.y<innerHeight-110));
    const right=points.filter(p=>p.x>450);
    const target=right[Math.floor(right.length/2)];
    const matches=async p=>{
      await page.waitForFunction(({x,y})=>{const b=document.querySelector('#line-guide'),r=b.getBoundingClientRect();
        return !b.hidden&&r.left<=x&&r.right>=x&&r.top<=y&&r.bottom>=y;},p);
    };
    await page.mouse.move(target.x,target.y);await matches(target);
    await page.waitForFunction(()=>Math.abs(document.querySelector('#line-guide').getBoundingClientRect().x-454)<.05);
    const mouseBand=await band.boundingBox();
    assert.ok(Math.abs(mouseBand.x-454)<.05);assert.ok(Math.abs(mouseBand.width-442)<.05);
    const nextLine=right[right.indexOf(target)+1];
    assert.ok(target.bottom<nextLine.top,'fixture has whitespace between lines');
    const guidePosition=()=>band.evaluate(async el=>{
      // Let the reader process the mouse move before sampling its destination.
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      return el.hidden ? null : el.style.transform;
    });
    const lastLine=await guidePosition();
    await page.mouse.move(target.x,(target.bottom+nextLine.top)/2);
    assert.equal(await guidePosition(),lastLine,'crossing whitespace keeps the guide on its line');
    await page.locator('#appearance').hover();
    assert.equal(await guidePosition(),lastLine,'leaving the chapter keeps the guide on its line');
    await page.mouse.move(nextLine.x,nextLine.y);await matches(nextLine);
    assert.notEqual(await guidePosition(),lastLine,'hovering another line moves the guide');
    assert.equal(await page.evaluate(()=>stanza.lineGuide.moveTo('#missing',0)),false);
    await page.evaluate(()=>stanza.lineGuide.reset());
    const from=await band.boundingBox();
    assert.equal(from.x,4);assert.equal(from.width,442);
    // A quick edge tap or a stationary press on the band must never reach the chapter.
    const touch=(type,x,y)=>page.evaluate(({type,x,y})=>{
      const d=document.querySelector('#book').contentDocument;
      const event=type==='click'||type==='contextmenu' ? new MouseEvent(type,{bubbles:true,cancelable:true,clientX:x,clientY:y})
        : new PointerEvent(type,{pointerType:'touch',pointerId:42,isPrimary:true,button:0,clientX:x,clientY:y,bubbles:true,cancelable:true});
      return d.elementFromPoint(x,y).dispatchEvent(event);
    },{type,x,y});
    const y=from.y+from.height/2;
    const tap=await page.evaluate(()=>stanza.state().controls);
    assert.equal(await touch('pointerdown',12,y),false);
    assert.ok(await band.evaluate(el=>el.classList.contains('held')));
    assert.equal(await touch('contextmenu',12,y),false);
    assert.equal(await touch('pointerup',12,y),false);
    assert.equal(await touch('click',12,y),false);
    assert.equal(await page.evaluate(()=>stanza.state().controls),tap);
    const freeY=y+from.height+8;
    assert.equal(await touch('pointerdown',12,freeY),true);
    assert.equal(await touch('contextmenu',12,freeY),true);
    await touch('pointerup',12,freeY);
    // Move immediately, then release beyond the starting rectangle.
    assert.equal(await touch('pointerdown',from.x+from.width-8,y),false);
    assert.equal(await touch('pointermove',target.x,target.y),false);
    assert.equal(await touch('pointerup',target.x,target.y),false);
    assert.equal(await band.evaluate(el=>getComputedStyle(el).transitionDuration),'0.45s');
    await page.waitForFunction(()=>{const x=document.getElementById('line-guide').getBoundingClientRect().x;return x>4 && x<454});
    await page.waitForFunction(({x,y})=>{
      const r=document.getElementById('line-guide').getBoundingClientRect();
      return Math.abs(r.left-454)<.1 && r.left<x && r.right>x && r.bottom<y && y-r.bottom<65;
    },target);
    await page.mouse.move(target.x+2,target.y);await matches(target);
    assert.equal(await page.evaluate(()=>stanza.state().page),0);
    const selection=await page.evaluate(id=>{
      const d=document.querySelector('#book').contentDocument, p=d.getElementById(id);
      const range=d.createRange();range.selectNodeContents(p);d.getSelection().removeAllRanges();d.getSelection().addRange(range);
      p.dispatchEvent(new MouseEvent('click',{bubbles:true,clientX:850}));
      return [d.getSelection().toString(),stanza.state().page];
    },target.id);
    assert.ok(selection[0].includes('Text for line')); assert.equal(selection[1],0);
    await page.evaluate(()=>document.querySelector('#book').contentDocument.getSelection().removeAllRanges());
    assert.equal(await page.evaluate(()=>stanza.lineGuide.moveTo('#r60',6)),true);
    await settled();
    assert.ok(await page.evaluate(()=>stanza.state().page)>0);
    assert.equal(await band.isVisible(),true);
    await page.evaluate(()=>stanza.previous());await settled();
    const bottom=await band.boundingBox();
    assert.ok(bottom.y>360 && bottom.x>450,'back lands on the last line in reading order');
    await page.evaluate(()=>stanza.next());await settled();
    const top=await band.boundingBox();
    assert.ok(top.y<240 && top.x<450,'forward lands on the first line');
    await page.evaluate(()=>stanza.goToChapter(1));await settled();
    await page.evaluate(()=>stanza.previous());await settled();
    assert.equal(await page.evaluate(()=>stanza.state().chapter),0);
    assert.ok((await band.boundingBox()).y>=top.y,'previous chapter lands at its final visible line');
    await page.evaluate(()=>stanza.goToChapter(1));await settled();
    assert.equal(await page.locator('#book-percent').innerText(),'Book 25%');
    await page.evaluate(()=>stanza.configure({columns:1,margin:64,line_guide:true}));await settled();
    const single=await band.boundingBox();assert.equal(single.x,4);assert.equal(single.width,892);
    await page.emulateMedia({reducedMotion:'reduce'});
    assert.equal(await band.evaluate(el=>{el.classList.add('glide');return getComputedStyle(el).transitionDuration}),'0s');
    await page.evaluate(()=>stanza.configure({line_guide:false}));await settled();
    assert.equal(await band.isVisible(),false);
    assert.equal(await page.evaluate(()=>stanza.lineGuide.moveTo('#r0')),false);
  } finally {await browser.close();await new Promise(resolve=>server.close(resolve));}
});
