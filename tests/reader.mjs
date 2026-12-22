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
  assert.equal(progress.estimate(0,0,10).minutes, 3,'an estimate is available on the first spread');
  for (const seconds of [1,500]) read(seconds);
  assert.equal(progress.estimate(0,0,10).minutes, 3,'rapid flips and idle time do not change the pace');
  read(10);
  assert.equal(progress.estimate(0,0,10).minutes, 3); // 1/3 measured pace, rounded to minutes
  read(10);
  assert.equal(progress.estimate(0,0,10).minutes, 4);
  read(120);
  assert.equal(progress.estimate(0,0,10).minutes, 4,'a rejected sample keeps the provisional estimate');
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

test('initial pace handles empty timing history, old chapter metadata and outliers', async () => {
  const {runInNewContext}=await import('node:vm');
  const make=runInNewContext((await readFile(root+'/book-progress.js','utf8'))+'\ncreateBookProgress');
  let now=0;
  const book=make([{bytes:18000}],()=>now);
  assert.equal(book.estimate(0,0,10).minutes,10);
  book.start();now+=30000;book.advance(0,10);
  assert.equal(book.estimate(0,0,10).minutes,8,'one sample refines the starting pace');
  const older=make([{},{}],()=>now);
  assert.equal(older.estimate(0,0,4).minutes,null);
  older.start();now+=15000;older.advance(0,4);
  assert.equal(older.estimate(0,0,4).minutes,2,'one timed spread suffices without chapter sizes');
  const partial=make([{bytes:1800},{}]);
  assert.equal(partial.estimate(0,0,2).minutes,2);
  const split=make([{bytes:18000}],()=>now);
  for(const seconds of [4,4,180,180]){
    split.start();now+=1000*seconds;split.advance(0,10);
  }
  assert.ok(Number.isFinite(split.estimate(0,0,10).minutes));
});

for (const engine of [chromium, webkit]) test(engine.name() + ': reading guide, touch selection and book status', async () => {
  const server = createServer(async (req,res) => {
    const url = new URL(req.url,'http://localhost');
    const files = ['index.html','styles.js','reader.js','line-guide.js','scrolling.js','book-progress.js','read-aloud.js'];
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
    assert.equal(await page.locator('#time-left').innerText(),'Left 3');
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

for (const engine of [chromium, webkit]) test(engine.name()+': continuous chapters, fixed guide and scrolling locators', async () => {
  const server = createServer(async (req,res) => {
    const name = new URL(req.url,'http://localhost').pathname.slice(1) || 'index.html';
    try {
      const data = await readFile(path.join(root,name));
      res.setHeader('Content-Type', name.endsWith('.js')?'text/javascript':'text/html');
      res.end(data);
    } catch { res.writeHead(404).end(); }
  });
  await new Promise(r => server.listen(0,'127.0.0.1',r));
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({hasTouch:true,viewport:{width:820,height:680}});
    const errors = [];
    page.on('pageerror',error=>errors.push(String(error)));
    await installResourceFixture(page);
    await page.goto('http://127.0.0.1:'+server.address().port);
    // Synthetic spine items have different heights and intentionally reuse the same ID.
    const chapters=Array.from({length:24},(_,i)=>({path:i+'.html',title:'Chapter '+i,bytes:4000}));
    const assets=Object.fromEntries(chapters.map(({path},i)=>[path,{mime:'text/html',data:Buffer.from(
      '<body><h2>Section '+i+'</h2>'+(i===23?'<div id="cover" style="height:100vh"></div>':'')+Array.from({length:i===2?2:34},(_,n)=>
        '<p id="p'+n+'">Line '+n+' in chapter '+i+'.</p>').join('')+'<a href="5.html#p8">Jump</a></body>'
    ).toString('base64')}]));
    await page.evaluate(data=>{
      window.positions=[];window.savedFixture=data;
      // Simulate a native WebView missing the iframe load notification while
      // prefetching the next chapter. A complete document must still be adopted.
      window.missedLoads=0;
      document.addEventListener('load',e=>{
        if(e.target.tagName==='IFRAME' && e.target.parentElement?.dataset.chapter==='2'){
          ++window.missedLoads;e.stopImmediatePropagation();
        }
      },true);
      window.addEventListener('click',e=>{
        if(e.target.href?.startsWith('stanza://position'))positions.push(JSON.parse(new URL(e.target.href).searchParams.get('data')));
      },true);
      fixtureLoad(data,{columns:3,line_guide:true,size:20},{chapter:1,progress:.5},{locale:'en'});
    },{chapters,assets,title:'Scrolling fixture',toc:[{title:'Fifth',path:'5.html#p8'}]});
    const visibleChapter=(index)=>page.waitForFunction(i=>stanza.state().ready && stanza.state().chapter===i,index);
    await visibleChapter(1);
    const inspect=()=>page.evaluate(()=>{
      const view=document.getElementById('scroll-book'),guide=document.getElementById('line-guide').getBoundingClientRect();
      const lines=[];
      for(const frame of view.querySelectorAll('iframe')){
        const origin=frame.getBoundingClientRect().top;
        for(const el of frame.contentDocument?.querySelectorAll('p,h2,a')||[]){
          const r=frame.contentDocument.createRange();r.selectNodeContents(el);
          for(const box of r.getClientRects())lines.push(origin+box.top+box.height/2);
        }
      }
      return {top:view.scrollTop,guide:guide.top+guide.height/2,nearest:Math.min(...lines.map(y=>Math.abs(y-innerHeight/2))),
        count:view.querySelectorAll('iframe').length,position:positions.at(-1)};
    });
    // A real wheel over the chapter must drive the enclosing native scrolling surface.
    const before=await inspect();assert.ok(Math.abs(before.guide-340)<.5);assert.ok(before.count<10);
    await page.mouse.move(350,300);await page.mouse.wheel(0,143);
    await page.waitForFunction(top=>document.querySelector('#scroll-book').scrollTop>top+50,before.top);
    await page.waitForTimeout(450);
    const after=await inspect();assert.ok(Math.abs(after.guide-340)<.5);assert.ok(after.nearest<1.5,JSON.stringify(after));

    if (engine===chromium) {
      const input=await page.context().newCDPSession(page);
      await input.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:360,y:340}]});
      for (const y of [328,312,296,282,268]) {
        await input.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:360,y}]});
        await page.waitForTimeout(40);
      }
      await input.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
      await page.waitForTimeout(500);
      const touch=await inspect();
      assert.ok(touch.top>after.top+25 && touch.nearest<1.5,'touch starting on the center guide must scroll and snap');
    }

    // The guide can center an exact text range and the wheel continues across the seam.
    assert.equal(await page.evaluate(()=>stanza.lineGuide.moveTo('#p33')),true);
    await page.waitForTimeout(250);
    const seam=await page.evaluate(()=>{
      const left=document.querySelector('[data-chapter="1"] iframe'),right=document.querySelector('[data-chapter="2"] iframe');
      return [left.getBoundingClientRect().bottom,right.getBoundingClientRect().top,innerHeight];
    });
    assert.ok(seam[0]>0&&seam[0]<seam[2]);assert.ok(Math.abs(seam[0]-seam[1])<1);
    await page.mouse.wheel(0,140);await visibleChapter(2);
    assert.ok(await page.evaluate(()=>missedLoads>0));
    await page.mouse.wheel(0,-180);await visibleChapter(1);

    await page.evaluate(()=>stanza.jump(0));await visibleChapter(5);
    await page.waitForTimeout(400);
    const anchorError=await page.evaluate(()=>{
      const f=document.querySelector('[data-chapter="5"] iframe'),p=f.contentDocument.querySelector('#p8');
      const range=p.ownerDocument.createRange();range.selectNodeContents(p);
      const r=range.getBoundingClientRect();return Math.abs(f.getBoundingClientRect().top+r.top+r.height/2-innerHeight/2);
    });
    assert.ok(anchorError<2,'fragment did not settle on its line: '+anchorError);
    const saved=(await inspect()).position;
    assert.ok(saved.progress>0&&saved.progress<1);
    await page.evaluate(pos=>fixtureLoad(savedFixture,{columns:3,line_guide:true,size:20},pos,{locale:'en'}),saved);
    await visibleChapter(5);await page.waitForTimeout(300);
    assert.ok(Math.abs((await inspect()).position.progress-saved.progress)<.02,'reopening restores the chapter position');
    await page.setViewportSize({width:600,height:730});await page.waitForTimeout(400);
    assert.ok(Math.abs((await inspect()).guide-365)<.5);
    await page.setViewportSize({width:820,height:680});await page.waitForTimeout(400);
    await page.evaluate(()=>stanza.configure({columns:1,size:20,line_guide:true}));await visibleChapter(5);
    assert.equal(await page.locator('#scroll-book iframe').count(),0);
    await page.evaluate(()=>stanza.configure({columns:3,size:20,line_guide:false}));await visibleChapter(5);
    assert.equal(await page.locator('#line-guide').isVisible(),false);
    await page.waitForTimeout(250);
    const free=await inspect();
    await page.mouse.wheel(0,47);await page.waitForTimeout(400);
    assert.ok(Math.abs((await inspect()).top-free.top-47)<2,'guide off leaves native scrolling unsnapped');
    await page.evaluate(()=>stanza.goToChapter(0));await visibleChapter(0);
    await page.evaluate(()=>stanza.goToChapter(23));await visibleChapter(23);
    const coverHeight = await page.locator('[data-chapter="23"] iframe').contentFrame().locator('#cover').evaluate(el=>el.offsetHeight);
    assert.equal(coverHeight,680);
    // Alice starts its chapter with white space closer to the preceding chapter's
    // last line. On odd-height screens the chapter boundary also lands on a half pixel.
    await page.setViewportSize({width:390,height:725});
    await page.evaluate(data=>fixtureLoad(data,{columns:3,line_guide:true},{chapter:3},{locale:'en'}),book);
    await visibleChapter(3);await page.waitForTimeout(450);
    assert.equal(await page.evaluate(()=>stanza.state().chapter),3);
    // A native WebView on a fractional-density phone can report the chapter start
    // a fraction of a CSS pixel above the requested scroll offset.
    await page.setViewportSize({width:412,height:684});
    await page.waitForFunction(()=>document.getElementById('scroll-book').clientHeight===684);
    await page.evaluate(()=>stanza.goToChapter(4));await visibleChapter(4);
    await page.evaluate(()=>stanza.goToChapter(3));await visibleChapter(3);
    const seamText=await page.evaluate(()=>{
      const view=document.getElementById('scroll-book'), section=view.children[3];
      const scroll=Object.getOwnPropertyDescriptor(Element.prototype,'scrollTop');
      Object.defineProperty(view,'scrollTop',{
        configurable:true,
        get(){return Math.max(0,scroll.get.call(this)-0.25)},
        set(value){scroll.set.call(this,value)}
      });
      try {
        view.scrollTop=section.offsetTop-view.clientHeight/2;
        return [stanza.state().text,section.querySelector('iframe').contentDocument.body.innerText.slice(0,100)];
      } finally { delete view.scrollTop; }
    });
    assert.equal(seamText[0],seamText[1],'the guide at the chapter opening reads the destination chapter');
    assert.deepEqual(errors,[]);
  } finally { await browser.close();server.close(); }
});

// The mock engine reports the same UTF-16 offsets as AVSpeechSynthesizer and Android TTS.
for (const engine of [webkit,chromium]) test(engine.name()+': read-aloud follows native boundaries across lines, spreads and chapters', async () => {
  const server=createServer(async (req,res)=>{
    const name=new URL(req.url,'http://localhost').pathname.slice(1)||'index.html';
    try {res.setHeader('Content-Type',name.endsWith('.js')?'text/javascript':'text/html');res.end(await readFile(path.join(root,name)));}
    catch {res.writeHead(404).end();}
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const browser=await engine.launch();
  let page;
  try {
    page=await browser.newPage({viewport:{width:880,height:510},reducedMotion:'reduce'});
    await installResourceFixture(page);
    await page.goto('http://127.0.0.1:'+server.address().port);
    await page.evaluate(()=>{
      window.spoken=[];
      window.addEventListener('click',e=>{
        if(e.target.id==='event' && e.target.hostname==='speech')spoken.push(JSON.parse(new URL(e.target.href).searchParams.get('data')));
      },true);
    });
    const chunks=Array.from({length:22},(_,i)=>'<p lang="fr">Passage '+i+' 😀 trans<em>parent</em> au soleil.</p>').join('');
    const html=['<p hidden>silent</p>',chunks,'<p>Final.</p>'];
    const chapters=html.map((_,i)=>({path:i+'.xhtml',title:String(i),bytes:100}));
    const assets=Object.fromEntries(html.map((s,i)=>[chapters[i].path,{mime:'application/xhtml+xml',data:Buffer.from('<html><body>'+s+'</body></html>').toString('base64')}]));
    for(const columns of [1,2,3]){
      await page.evaluate(({columns,chapters,assets})=>{
        spoken.length=0;fixtureLoad({chapters,toc:chapters,assets},{columns,size:23,margin:24,speech:'boundaries',line_guide:false},{},{locale:'en',readAloud:'Play',pauseSpeech:'Pause',resumeSpeech:'Resume'});
      },{columns,chapters,assets});
      await page.waitForFunction(()=>stanza.state().ready);
      const button=page.locator('#read-aloud');
      await button.click();
      await page.waitForFunction(()=>spoken.length>0);
      const first=await page.evaluate(()=>spoken[0]);
      assert.equal(first.language,'fr');assert.match(first.text,/0 😀 transparent/);
      const offset=first.text.indexOf('transparent');
      await page.evaluate(({first,offset})=>stanza.speechResult(first.id,'boundary',offset),{first,offset});
      assert.equal(await page.evaluate(()=>stanza.state().speech.offset),offset);
      await button.click();
      assert.equal(await button.getAttribute('aria-label'),'Resume');
      await page.evaluate(id=>stanza.speechResult(id,'finished',0),first.id);
      assert.equal(await page.evaluate(()=>spoken.length),1);
      await button.click();
      await page.waitForFunction(()=>spoken.length===2);
      assert.match(await page.evaluate(()=>spoken.at(-1).text),/^transparent/,'resume in mode '+columns);
      const replaced=await page.evaluate(columns=>{
        const old=spoken.at(-1);
        stanza.configure({columns,size:23,margin:24,speech:'boundaries',line_guide:false,speech_rate:1.5});
        stanza.speechResult(old.id,'finished',0);
        return old.id;
      },columns);
      await page.waitForFunction(id=>spoken.at(-1).id!==id,replaced);
      assert.match(await page.evaluate(()=>spoken.at(-1).text),/^transparent/,'rate change keeps the spoken word');
      assert.equal(await page.evaluate(()=>stanza.state().speech.playing),true);
      const observed=await page.evaluate(async columns=>{
        let maxPage=0,maxScroll=0,right=false;
        for(let i=0;i<65;i++){
          const request=spoken.at(-1);
          if(request.text==='Final.'){stanza.speechResult(request.id,'finished',0);break;}
          const end=request.text.lastIndexOf('soleil');
          if(end>=0)stanza.speechResult(request.id,'boundary',end);
          const band=document.getElementById('line-guide').getBoundingClientRect();
          if(columns===3 && Math.abs(band.y+band.height/2-innerHeight/2)>2)throw Error('guide left center');
          right||=band.x>innerWidth/2;
          maxPage=Math.max(maxPage,stanza.state().page);
          maxScroll=Math.max(maxScroll,document.querySelector('#scroll-book').scrollTop);
          stanza.speechResult(request.id,'finished',0);
          const deadline=performance.now()+4000;
          while(spoken.at(-1)===request && performance.now()<deadline)await new Promise(r=>setTimeout(r,10));
          if(spoken.at(-1)===request)throw Error('speech did not advance '+JSON.stringify(stanza.state()));
        }
        return {maxPage,maxScroll,right};
      },columns);
      await page.waitForFunction(()=>!stanza.state().speech.playing);
      assert.equal(await page.evaluate(()=>spoken.at(-1).text),'Final.');
      assert.equal(await page.locator('#line-guide').isVisible(),false);
      if(columns===3)assert.ok(observed.maxScroll>400);
      else assert.ok(observed.maxPage>0);
      if(columns===2)assert.ok(observed.right);
    }
    // Completion-only engines must advance the guide without word events. Keep the
    // following request on hold, just as a slow platform voice would do.
    await page.evaluate(()=>{
      const text='Read each displayed line in sequence. '.repeat(24).replaceAll('.', ',');
      const entry={title:'Fixture',path:'lines.xhtml',bytes:100};
      const asset={mime:'application/xhtml+xml',data:btoa('<html><body><p>'+text+'</p></body></html>')};
      spoken.length=0;
      fixtureLoad({chapters:[entry],toc:[entry],assets:{'lines.xhtml':asset}},{columns:1,size:32,margin:36,speech:'lines'},{},{locale:'en'});
    });
    await page.waitForFunction(()=>stanza.state().ready);
    await page.locator('#read-aloud').click();
    await page.waitForFunction(()=>spoken.length===1);
    const before=await page.locator('#line-guide').boundingBox();
    await page.evaluate(()=>stanza.speechResult(spoken[0].id,'finished',0));
    await page.waitForFunction(()=>spoken.length===2);
    const after=await page.locator('#line-guide').boundingBox();
    assert.ok(after.y>before.y+5,'completion moves the guide to the next displayed line');
    await page.evaluate(()=>stanza.speechResult(spoken[1].id,'failed',0));
    assert.equal(await page.evaluate(()=>stanza.state().speech.playing),false);
    assert.equal(await page.locator('#line-guide').isVisible(),false);
  } finally {await page?.unrouteAll({behavior:'wait'});await browser.close();await new Promise(r=>server.close(r));}
});

for (const engine of [webkit,chromium]) test(engine.name()+': speech seeks to the dragged or scrolled guide', async () => {
  const server=createServer(async (req,res)=>{
    const file=new URL(req.url,'http://localhost').pathname.slice(1)||'index.html';
    try {res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':'text/html');res.end(await readFile(path.join(root,file)));}
    catch {res.writeHead(404).end();}
  });
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const browser=await engine.launch();
  const page=await browser.newPage({viewport:{width:900,height:690},reducedMotion:'reduce'});
  try {
    await installResourceFixture(page);
    await page.goto('http://127.0.0.1:'+server.address().port);
    await page.evaluate(()=>{
      window.requests=[];
      window.addEventListener('click',e=>{
        if(e.target.id==='event' && e.target.hostname==='speech')requests.push(JSON.parse(new URL(e.target.href).searchParams.get('data')));
      },true);
      window.loadSeekFixture=(columns,enabled)=>{
        const chapters=['a','b'].map(key=>({path:key+'.xhtml',title:key,bytes:1000}));
        const assets={};
        for(const {path,title} of chapters) {
          const text=Array.from({length:580},(_,i)=>title+String(i).padStart(3,'0')).join(' ');
          assets[path]={mime:'application/xhtml+xml',data:btoa('<html><body><p>'+text+'</p></body></html>')};
        }
        fixtureLoad({chapters,toc:chapters,assets},{columns,line_guide:enabled,size:22,speech:'boundaries'},{},{locale:'en'});
      };
      // Measure the fixture's labelled words independently of the reader's line locator.
      window.highlightedWord=()=>{
        const band=document.getElementById('line-guide').getBoundingClientRect();
        const middle=band.top+band.height/2;
        for(const frame of document.querySelectorAll('iframe')) {
          if(!frame.offsetWidth)continue;
          const text=frame.contentDocument?.querySelector('p')?.firstChild;
          if(!text)continue;
          const origin=frame.getBoundingClientRect();
          const range=text.ownerDocument.createRange();
          for(const match of text.data.matchAll(/[ab]\d{3}/g)) {
            range.setStart(text,match.index);range.setEnd(text,match.index+1);
            const rect=range.getBoundingClientRect();
            if(rect.width>0 && origin.top+rect.top<=middle && middle<=origin.top+rect.bottom &&
               origin.left+rect.left>=band.left && origin.left+rect.left<band.right)return match[0];
          }
        }
      };
      window.pressGuide=(type,x,y,pointerType='touch')=>{
        const doc=document.querySelector('#book').contentDocument;
        const target=doc.elementFromPoint(x,y)||doc.documentElement;
        return !target.dispatchEvent(new PointerEvent(type,{pointerType,pointerId:7,isPrimary:true,button:0,
          buttons:type==='pointerup'?0:1,bubbles:true,cancelable:true,clientX:x,clientY:y}));
      };
    });
    const play=()=>page.locator('#read-aloud').click();
    const ready=()=>page.waitForFunction(()=>stanza.state().ready && !stanza.state().animating);
    const count=()=>page.evaluate(()=>requests.length);
    async function expectSpeech(word,n) {
      assert.ok(word,'a labelled fixture word intersects the guide');
      await page.waitForFunction(n=>requests.length>n,n);
      assert.equal(await page.evaluate(()=>requests.at(-1).text.split(' ')[0]),word);
    }
    for (const columns of [1,2]) {
      await page.evaluate(c=>loadSeekFixture(c,false),columns);await ready();
      let n=await count();await play();await expectSpeech('a000',n);
      const stale=await page.evaluate(()=>requests.at(-1).id);
      const selected=await page.evaluate(({stale,columns})=>{
        const band=document.getElementById('line-guide'),start=band.getBoundingClientRect();
        const pointer=columns===1?'mouse':'touch';
        if(!pressGuide('pointerdown',start.left+30,start.top+start.height/2,pointer))throw Error('the playing guide did not take the touch');
        if(!stanza.state().speech.paused)throw Error('the old utterance continued during the drag');
        pressGuide('pointermove',innerWidth*.75,innerHeight*.58,pointer);
        const word=highlightedWord();
        stanza.speechResult(stale,'boundary',12);stanza.speechResult(stale,'finished',0);
        if(highlightedWord()!==word)throw Error('obsolete callback moved the held guide');
        pressGuide('pointerup',innerWidth*.75,innerHeight*.58,pointer);
        return word;
      },{stale,columns});
      assert.notEqual(selected,'a000');await expectSpeech(selected,n+1);
      await play();await page.waitForFunction(()=>stanza.state().speech.paused);
      const pausedSelection=await page.evaluate(()=>{
        const band=document.getElementById('line-guide').getBoundingClientRect();
        pressGuide('pointerdown',band.left+20,band.top+band.height/2);
        pressGuide('pointermove',innerWidth*.25,innerHeight*.40);
        pressGuide('pointerup',innerWidth*.25,innerHeight*.40);
        return highlightedWord();
      });
      assert.notEqual(pausedSelection,selected);
      assert.equal(await page.evaluate(()=>stanza.state().speech.paused),true);
      n=await count();await play();await expectSpeech(pausedSelection,n);
      await page.evaluate(()=>stanza.next());await ready();
      let word=await page.evaluate(()=>highlightedWord());n=await count();
      await play();await expectSpeech(word,n);
      // Backward navigation lands on the last line. The speech-only guide stays visible.
      await page.evaluate(()=>stanza.previous());await ready();
      word=await page.evaluate(()=>highlightedWord());assert.notEqual(word,'a000');n=await count();
      await play();await expectSpeech(word,n);
    }
    await page.evaluate(()=>loadSeekFixture(3,true));await ready();
    let n=await count();await play();await page.waitForFunction(n=>requests.length>n,n);
    await play();await page.waitForFunction(()=>stanza.state().speech.paused);
    const seekScrolled=async fraction=>{
      await page.evaluate(f=>{
        const view=document.getElementById('scroll-book'),slot=view.children[1];
        view.scrollTop=slot.offsetTop+slot.offsetHeight*f-innerHeight/2;
      },fraction);
      await page.waitForFunction(()=>stanza.state().ready && stanza.state().chapter===1 && highlightedWord()?.startsWith('b'));
      await page.waitForTimeout(220); // allow the scroll surface's line snap to finish
      const word=await page.evaluate(()=>highlightedWord());
      const n=await count();await play();await expectSpeech(word,n);
    };
    await seekScrolled(.25);await play();
    await seekScrolled(.70);
  } finally {await page.unrouteAll({behavior:'wait'});await browser.close();await new Promise(r=>server.close(r));}
});
