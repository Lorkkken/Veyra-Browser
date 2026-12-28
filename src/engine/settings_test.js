(async()=>{
 if(window.veyraTestActive)return;
 window.veyraTestActive=true;
 const $=s=>document.querySelector(s), id=s=>document.getElementById(s);
 const pause=ms=>new Promise(r=>setTimeout(r,ms));
 const check=(v,m)=>{if(!v)throw Error(m)};
 async function until(fn,msg){for(let i=0;i<100;i++){if(fn())return;await pause(40)}throw Error(msg)}
 const origin='@fixture@',restart=Boolean(@restart@);
 const post=m=>chrome.webview.postMessage('test:'+m);
 const change=(e,v)=>{e.value=v;e.dispatchEvent(new Event('input',{bubbles:true}))};
 const key=(e,k)=>e.dispatchEvent(new KeyboardEvent('keydown',{key:k,bubbles:true,cancelable:true}));
 async function menu(e){
   const b=e.nextElementSibling;
   check(b.classList.contains('v-select')&&!b.disabled,'trigger '+e.id);
   b.scrollIntoView({block:'center'});await pause(60);b.click();await pause(220);
   const list=id(b.getAttribute('aria-controls')),rect=list.getBoundingClientRect();
   check(rect.top>=0&&rect.bottom<=innerHeight+1&&rect.width>0&&list.classList.contains('open'),'placement '+[location.href,e.id,rect.top,rect.bottom,rect.width,innerHeight,list.className]);
   check(list.children.length===e.options.length&&list.firstChild.offsetHeight===32,'rows '+e.id);
   key(b,'ArrowDown');key(b,'ArrowUp');key(b,'Escape');
   check(b.getAttribute('aria-expanded')==='false','escape '+e.id);
   b.click();key(b,'Tab');check(b.getAttribute('aria-expanded')==='false','tab '+e.id);
   b.click();document.body.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}));
   check(b.getAttribute('aria-expanded')==='false','outside '+e.id);
 }
 if(location.hostname.startsWith('downloads')){
   if(location.pathname==='/panel'){
     display('panel-open');
     display({theme:'dark',clear:true,items:Array.from({length:14},(_,i)=>({id:String(i),name:'long'.repeat(50)+'.txt',status:'complete',received:4,total:4,folder:true,remove:true,eta:null}))});
     for(const scale of [100,125,150,175,200]){
       post('panel'+scale);
       await until(()=>devicePixelRatio===scale/100&&Math.abs(innerWidth-380)<=1,'panel scale '+scale);
       await pause(280);
       const footer=$('footer').getBoundingClientRect(), main=$('main').getBoundingClientRect(), list=id('items');
       check(footer.bottom<main.bottom&&footer.right<main.right&&main.right<=innerWidth+1&&main.bottom<=innerHeight+1,'footer '+scale);
       check(list.scrollHeight>list.clientHeight&&list.scrollWidth===list.clientWidth&&$('h2').scrollWidth>$('h2').clientWidth,'panel overflow '+scale);
       list.scrollTop=list.scrollHeight;check(list.scrollTop>0&&$('footer').getBoundingClientRect().bottom===footer.bottom,'panel scroll');
     }
     post('ok');return;
   }
   await menu($('select'));
   if(!restart){
     location.href=origin+'/slow';
     await until(()=>$('[data-status=downloading]'),'slow download');
     post('parallel');
     await until(()=>$('[data-status=complete]'),'parallel download');
     post('close-tab');
     $('[data-status=downloading] button[title="Отменить"]').click();
     await until(()=>$('[data-status=cancelled]'),'cancel download');
   }else await until(()=>$('[data-status=cancelled]')&&$('[data-status=complete]'),'persisted downloads');
   location.href='/panel';return;
 }
 if(location.pathname==='/privacy'){
   for(const e of $('#privacy').querySelectorAll('select'))await menu(e);
   location.href='/bookmarks';return;
 }
 if(location.pathname==='/bookmarks'){
   await until(()=>id('saved').textContent.includes('Firefox test'),'persisted bookmarks');
   await menu(id('group'));
   const group=name=>[...id('groups').children].find(r=>r.textContent===name);
   if(!group('QA')){
     id('groupName').value='Before';id('newGroup').requestSubmit();
     await until(()=>group('Before'),'add folder');
     const trigger=group('Before').querySelector('button');
     trigger.scrollIntoView({block:'end'});trigger.click();
     const bounds=id('groupMenu').getBoundingClientRect(), ren=id('renameGroup').getBoundingClientRect(), del=id('deleteGroup').getBoundingClientRect();
     check(bounds.width>=160&&bounds.left>=0&&bounds.right<=innerWidth&&bounds.top>=0&&bounds.bottom<=innerHeight,'menu bounds');
     check(ren.height===34&&del.height===34&&del.top-ren.bottom===4&&ren.left-bounds.left===7,'menu dimensions');
     check(document.activeElement===id('renameGroup')&&getComputedStyle(id('renameGroup')).outlineOffset==='-2px','menu focus');
     id('renameGroup').click();
     id('groupTitle').value='QA';$('#groupDialog .primary').click();
     await until(()=>group('QA'),'rename');
     post('empty');await pause(400);
     id('group').value='QA';id('name').value='New';id('url').value=origin+'/redirect';id('edit').requestSubmit();
     await until(()=>$('#saved a').textContent==='New','add');
     $('#saved button').click();id('name').value='Redirect';id('edit').requestSubmit();
     await until(()=>$('#saved a').textContent==='Redirect','edit');
     post('folder');return;
   }
   if(restart){
     post('notice-on');post('prompt-off');
     const rows=id('groups');
     const many=Array.from({length:100},(_,i)=>groupRow('Long folder '.repeat(15)+i));
     rows.append(...many);
     check(rows.scrollHeight>rows.clientHeight&&rows.scrollWidth===rows.clientWidth,'folder grid');
     many.forEach(r=>r.remove());
     group('QA').querySelector('button').click();id('deleteGroup').click();$('#groupDialog .primary').click();
     await until(()=>!group('QA')&&$('#saved a').textContent==='Redirect','delete group');
     $('#saved article button:last-child').click();$('#remove .primary').click();
     await until(()=>!id('saved').textContent.includes('Redirect'),'delete bookmark');
   }
   location.href='/visits';return;
 }
 if(location.pathname==='/visits'){
   await until(()=>$('#visitList').children.length===2,'history');
   location.href='https://downloads.veyra.invalid/';return;
 }
 await until(()=>typeof draft!=='undefined'&&draft,'initial state');
 const section=s=>$('nav [aria-controls="'+s+'"]').click();
 for(const e of $('#basic').querySelectorAll('select'))await menu(e);
 check(!id('update-auto').checked&&id('update-notify').checked,'update defaults');
 post('notice-on');id('update-notify').click();await pause(250);
 post('notice-off');check(!id('update-auto').checked,'independent toggle');
 id('update-notify').click();await pause(250);post('notice-on');
 section('advanced');
 await until(()=>id('defaultStatus').textContent.includes('https'),'Windows associations');
 check(id('checkDefault').checked,'startup default');
 post('never');await until(()=>!id('checkDefault').checked,'never');
 post('prompt-off');
 id('checkDefault').click();await pause(200);check(id('checkDefault').checked,'enabled');
 id('checkDefault').click();await pause(200);post('prompt-off');
 const first=id('sysDefault').getBoundingClientRect(), second=id('sysRefresh').getBoundingClientRect();
 check(first.height===36&&second.height===36&&second.left-first.right===8,'advanced spacing');
 const actions=id('sysRefresh').parentNode;
 actions.style.width='280px';
 check(id('sysRefresh').getBoundingClientRect().top-id('sysDefault').getBoundingClientRect().bottom===8,'advanced wrap');
 actions.style.width='';
 id('sysRefresh').click();
 section('downloads');check(!id('askDownload').checked,'default auto save');
 id('askDownload').click();await pause(200);check(id('askDownload').checked,'ask download');
 id('askDownload').click();await pause(200);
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
