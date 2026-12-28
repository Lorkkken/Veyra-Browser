(async()=>{
 const $=s=>document.querySelector(s), id=s=>document.getElementById(s);
 const pause=ms=>new Promise(r=>setTimeout(r,ms));
 const check=(v,m)=>{if(!v)throw Error(m)};
 async function until(fn,msg){for(let i=0;i<100;i++){if(fn())return;await pause(40)}throw Error(msg)}
 const post=m=>chrome.webview.postMessage('test:'+m);
 const change=(e,v)=>{e.value=v;e.dispatchEvent(new Event('input',{bubbles:true}))};
 const key=(e,k)=>e.dispatchEvent(new KeyboardEvent('keydown',{key:k,bubbles:true,cancelable:true}));
 async function menu(e){
   const b=e.nextElementSibling;
   check(b.classList.contains('v-select')&&!b.disabled,'trigger '+e.id);
   b.scrollIntoView({block:'center'});await pause(60);b.click();await pause(220);
   const list=id(b.getAttribute('aria-controls')),rect=list.getBoundingClientRect();
   check(rect.top>=0&&rect.bottom<=innerHeight+1&&rect.width>0&&list.classList.contains('open'),'placement '+e.id);
   check(list.children.length===e.options.length&&list.firstChild.offsetHeight===32,'rows '+e.id);
   key(b,'ArrowDown');key(b,'ArrowUp');key(b,'Escape');
   check(b.getAttribute('aria-expanded')==='false','escape '+e.id);
   b.click();key(b,'Tab');check(b.getAttribute('aria-expanded')==='false','tab '+e.id);
   b.click();document.body.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}));
   check(b.getAttribute('aria-expanded')==='false','outside '+e.id);
 }
 if(location.hostname.startsWith('downloads')){
   await menu($('select'));post('ok');return;
 }
 if(location.pathname==='/privacy'){
   for(const e of $('#privacy').querySelectorAll('select'))await menu(e);
   location.href='/bookmarks';return;
 }
 if(location.pathname==='/bookmarks'){
   await until(()=>id('saved').textContent.includes('Firefox test'),'persisted bookmarks');
   await menu(id('group'));location.href='/visits';return;
 }
 if(location.pathname==='/visits'){
   await until(()=>$('#visitList').children.length===2,'history');
   location.href='https://downloads.veyra.invalid/';return;
 }
 await until(()=>typeof draft!=='undefined'&&draft,'initial state');
 const section=s=>$('nav [aria-controls="'+s+'"]').click();
 for(const e of $('#basic').querySelectorAll('select'))await menu(e);
 section('search');await menu(id('provider'));
 section('home');await menu(id('format'));
 const b=id('format').nextElementSibling;
 b.click();key(b,'End');key(b,'Enter');check(id('format').value==='iso','enter');
 for(const scale of [1,1.25,1.5,1.75,2]){
   if(scale!==1){post(scale*100);await until(()=>devicePixelRatio===scale,'scale '+scale)}
   const size=id('size');
   size.scrollIntoView({block:'center'});size.focus();await pause(100);
   const y=scrollY,top=size.getBoundingClientRect().top;
   for(const input of [size,id('dim')]){
     const track=input.parentNode;
     for(const v of [input.min,input.max]){
       change(input,v);
       const left=parseFloat(getComputedStyle(track,'::after').left);
       check(track.offsetWidth===160&&Math.abs(left-(v===input.max?160:0))<1,'slider '+input.id+' '+left);
     }
   }
   for(const k of ['date','clock','twelve','show-search']){id(k).click();id(k).click()}
   change(id('color'),'#ab12cd');change(id('background'),'#313343');
   await pause(450);
   check(Math.abs(top-size.getBoundingClientRect().top)<1&&scrollY===y&&document.activeElement===size&&!id('home').hidden,JSON.stringify({scale,top,after:size.getBoundingClientRect().top,y,scrollY,focus:document.activeElement.id}));
   const n=size.closest('.v-slider').querySelector('input[type=number]');
   n.focus();n.value='999';n.blur();check(size.value==='96','clamp');
   n.focus();n.value='67';key(n,'Enter');check(size.value==='67','number');
 }
 post('reset');await until(()=>devicePixelRatio===1,'100%');
 const canvas=document.createElement('canvas'),dt=new DataTransfer();
 dt.items.add(new File([await new Promise(r=>canvas.toBlob(r))],'test.png',{type:'image/png'}));
 id('picture').files=dt.files;id('picture').dispatchEvent(new Event('change'));
 await until(()=>draft.image&&!dirty,'picture');
 change(id('dim'),'0');change(id('dim'),'80');
 check(id('preview').style.backgroundImage.startsWith('url('),'preview image');
 for(const name of ['Light','Dark','Veyra']){
  section('appearance');$('input[value="'+name+'"]').click();
  await until(()=>document.documentElement.dataset.theme===name.toLowerCase(),'theme '+name);
  section('home');id('clock').click();id('clock').click();
  section('data');await until(()=>!busy&&available.includes('marks'),'discovery '+id('importResult').textContent);
  const mark=$('[data-category=marks]');mark.click();check(!mark.checked,'checkbox');mark.click();
 }
 await menu(id('sourceBrowser'));await menu(id('sourceProfile'));
 for(const browser of ['Chrome','Firefox']){
   if(browser==='Firefox'){
    const button=id('sourceBrowser').nextElementSibling;
    button.click();key(button,'Home');for(let i=0;i<3;i++)key(button,'ArrowDown');key(button,'Enter');
    await until(()=>!busy&&available.includes('marks')&&id('sourceBrowser').value==='Firefox','Firefox profile');
   }
   $('[data-category=visits]').click();
   if(browser==='Chrome')$('[data-category=search]').click();
   for(const count of [2,0]){
    id('applyImport').click();
    await until(()=>!busy,'merge');
    check(id('importResult').textContent.includes('посещений — '+count+'.'),browser+' '+id('importResult').textContent);
   }
 }
 section('search');
 check(id('provider').value==='Bing','search provider refresh');
 location.href='/privacy';
})().catch(e=>chrome.webview.postMessage('test:'+e.message));
