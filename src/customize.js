let draft,savedImage='',image=null,dirty=false,revision=0,serial=0;
const fields=['clock','size','color','twelve','date','format','show-search','background','dim'];
function saveHome(immediate=false){
  if(!draft)return;
  dirty=true;
  el('home-save-state').textContent='Сохранение…';
  bridge.postMessage(JSON.stringify({action:'Home',home:draft,image:draft.image?image:null,serial:++serial,immediate}));
  if(image)savedImage=image;
  image=null;
}
function editHome(changed){
  preview(changed);
  saveHome();
}
function preview(changed){
  if(!draft)return;
  displayHome(el('preview'),draft,image??savedImage,changed);
  el('plain').disabled=!draft.image;
}
function shortcuts(){
  el('shortcuts').replaceChildren(...draft.links.map(({title,url},index)=>{
    function move(to){
      const [link]=draft.links.splice(index,1);
      if(to!==null)draft.links.splice(to,0,link);
      shortcuts();editHome('links');
    }
    const up=button('Выше',()=>move(index-1)),down=button('Ниже',()=>move(index+1));
    up.disabled=index===0;down.disabled=index===draft.links.length-1;
    return row(node('strong',title),url,up,down,button('Удалить',()=>move(null)));
  }));
}
function syncSettings(p){
  el('startup').value=p.restore?'restore':'new';
  el('provider').value=p.search;
  el('template').value=p.custom;
  el('custom-search').hidden=p.search!=='Custom';
  el('suggest').checked=p.suggestions;
  if(!dirty&&JSON.stringify(draft)!==JSON.stringify(p.home))loadHome(p.home);
}
function loadHome(home){
  draft=home;
  for(const id of fields){
    const input=el(id),value=draft[id==='show-search'?'search':id];
    if(input.type==='checkbox')input.checked=value;
    else input.value=value|| (input.type==='color'?getComputedStyle(document.documentElement).getPropertyValue(id==='color'?'--text':'--background').trim():value);
  }
  shortcuts();preview();
}
for(const id of fields){
  el(id).oninput=({target})=>{
    if(!draft)return;
    const value=target.type==='checkbox'?target.checked:target.type==='range'?target.valueAsNumber:target.value;
    draft[id==='show-search'?'search':id]=value;
    if(id==='background') {clearPicture();}
    editHome(id);
  };
}
submit('add-link',()=>{
  const title=el('link-title').value.trim();
  let url;
  try {url=new URL(el('link-url').value)} catch {el('status').textContent='Некорректный адрес.';return}
  if(!title||!['https:','http:'].includes(url.protocol)||url.username||url.password||url.href.length>2048||draft.links.length>=24){
    el('status').textContent='Укажите название и адрес HTTP(S) без пароля. Допускается до 24 ссылок.';return;
  }
  draft.links.push({title,url:url.href});shortcuts();editHome('links');el('add-link').reset();
});
el('choose-picture').onclick=()=>el('picture').click();
function clearPicture(){
  revision++;el('save-home').disabled=false;
  el('picture-name').textContent='PNG, JPEG или WebP';
  draft.image=false;image=null;savedImage='';
}
el('picture').onchange=async({target})=>{
  const file=target.files[0];if(!file)return;
  const current=++revision;
  target.value='';el('save-home').disabled=true;
  try {
    if(!['image/png','image/jpeg','image/webp'].includes(file.type)||file.size>20*1024*1024)throw Error();
    const bitmap=await createImageBitmap(file);
    try {
      if(current!==revision)return;
      const scale=Math.min(1,2560/Math.max(bitmap.width,bitmap.height));
      const canvas=document.createElement('canvas');
      canvas.width=Math.max(1,Math.round(bitmap.width*scale));
      canvas.height=Math.max(1,Math.round(bitmap.height*scale));
      canvas.getContext('2d').drawImage(bitmap,0,0,canvas.width,canvas.height);
      const blob=await new Promise(resolve=>canvas.toBlob(resolve,'image/webp',.86));
      if(!blob||blob.size>2999900)throw Error();
      const data=await new Promise((resolve,reject)=>{
        const reader=new FileReader();reader.onload=()=>resolve(reader.result);reader.onerror=reject;reader.readAsDataURL(blob);
      });
      if(current!==revision)return;
      image=data;draft.image=true;el('picture-name').textContent=file.name;editHome('image');
    } finally {bitmap.close()}
  } catch {
    el('picture-name').textContent='Ошибка чтения. PNG, JPEG или WebP до 20 МБ.';
  } finally {if(current===revision)el('save-home').disabled=false}
};
el('plain').onclick=()=>{clearPicture();editHome('image')};
el('save-home').onclick=()=>saveHome(true);
el('reset-home').onclick=()=>{revision++;send('ResetHome')};
el('startup').onchange=e=>send('Startup',{restore:e.target.value==='restore'});
el('provider').onchange=e=>{
  el('custom-search').hidden=e.target.value!=='Custom';
  if(el('custom-search').hidden)send('Provider',{search:e.target.value,custom:''});
};
submit('custom-search',()=>send('Provider',{search:'Custom',custom:el('template').value.trim()}));
el('suggest').onchange=e=>send('Suggestions',{enabled:e.target.checked});
el('forget').onclick=()=>send('Forget');
bridge.addEventListener('message',({data})=>{
  if(data.homeSaved===serial||data.resetHome){
    dirty=false;
    if(data.resetHome){clearPicture();loadHome(data.resetHome)}
    el('home-save-state').textContent='Сохранено';
  }
  if(data.forgotten)el('status').textContent='История подсказок очищена.';
});
