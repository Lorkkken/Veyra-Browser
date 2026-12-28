const browserField=el('sourceBrowser'),profileField=el('sourceProfile');
const categories=[...el('categories').querySelectorAll('input')];
let profiles=[],available=[],busy=false,scanMessages=[];
function setBusy(value){
  busy=value;
  for(const control of [browserField,el('findProfiles'),el('browseProfile')])control.disabled=value;
  profileField.disabled=value||!profileField.options.length;
  el('cancelImport').hidden=el('importProgress').hidden=!value;
  for(const box of categories)box.disabled=value||!available.includes(box.dataset.category);
  updateImport();
}
function updateImport(){
  el('applyImport').disabled=busy||!categories.some(c=>c.checked&&!c.disabled);
  el('tabNotice').hidden=!categories.find(c=>c.dataset.category==='tabs').checked;
}
function importCommand(command){
  if(command!=='Cancel')setBusy(true);
  send('Import',{command});
}
function clearPreview(){
  available=[];
  for(const box of categories){
    box.checked=false;
    box.disabled=true;
    el('hint-'+box.dataset.category).textContent='';
  }
  updateImport();
}
function scanProfiles(){
  if(busy)return;
  clearPreview();
  importCommand('Scan');
}
function inspect(){
  clearPreview();
  if(!profileField.options.length){
    setBusy(false);
    const reason=scanMessages.find(m=>m.startsWith(browserField.value+' —'));
    el('importResult').textContent=reason||'Профиль не найден. Возможно, браузер не установлен. Для другого расположения выберите папку в дополнительных параметрах.';
    return;
  }
  importCommand({Inspect:{index:Number(profileField.value)}});
}
function selectBrowser(index){
  const options=[];
  profiles.forEach((p,i)=>{if(p.browser===browserField.value)options.push(new Option(p.name,String(i)))});
  profileField.replaceChildren(...options);
  if(Number.isInteger(index)&&profiles[index]?.browser===browserField.value)profileField.value=String(index);
  inspect();
}
function showImport(s){
  if(s.profiles){
    const previous=profileField.options.length?profiles[Number(profileField.value)]:null;
    profiles=s.profiles;
    scanMessages=s.messages||[];
    const chosen=s.chosen??profiles.findIndex(p=>previous&&p.browser===previous.browser&&p.name===previous.name);
    const match=profiles[chosen]||profiles.find(p=>p.browser===browserField.value)||profiles[0];
    if(match)browserField.value=match.browser;
    for(const o of browserField.options){
      o.dataset.title??=o.textContent;
      const known=scanMessages.some(m=>m.startsWith(o.value+' —'));
      o.textContent=o.dataset.title+(profiles.some(p=>p.browser===o.value)?'':known?' · нет профилей':' · не найден');
    }
    selectBrowser(chosen);
    return;
  }
  if(s.info){
    if(Number(profileField.value)!==s.index){setBusy(false);return}
    const {categories:values}=s.info;
    available=s.info.available;
    for(const box of categories){
      const key=box.dataset.category,detail=values[key];
      box.checked=key==='marks'&&available.includes(key);
      el('hint-'+key).textContent=detail===0?'Нет записей':String(detail);
    }
    el('importResult').textContent=available.length?'Доступно категорий — '+available.length+' из 5. Повторные записи будут пропущены.':'Нет доступных данных. Проверьте профиль и обновите список.';
  }else if(s.text)el('importResult').textContent=s.text;
  setBusy(!!s.busy);
}
el('findProfiles').onclick=scanProfiles;
browserField.onchange=()=>selectBrowser();
profileField.onchange=inspect;
el('browseProfile').onclick=()=>send('Import',{command:{Folder:{browser:browserField.value}}});
el('categories').onchange=updateImport;
el('applyImport').onclick=()=>{
  const options=Object.fromEntries(categories.map(box=>[box.dataset.category,!box.disabled&&box.checked]));
  importCommand({Apply:{index:Number(profileField.value),options}});
};
el('cancelImport').onclick=()=>importCommand('Cancel');
function showVisits({offset,total,entries}){
  el('visitList').replaceChildren(...entries.map(([url,time])=>{
    const a=node('a',url);
    a.href=url;
    return row(a,new Date(time*1000).toLocaleString('ru-RU'));
  }));
  el('visitCount').textContent=total?(offset+1)+'–'+(offset+entries.length)+' из '+total:'Нет посещений';
  el('newer').disabled=offset===0;
  el('older').disabled=offset+entries.length>=total;
  el('newer').onclick=()=>send('Visits',{offset:Math.max(0,offset-50)});
  el('older').onclick=()=>send('Visits',{offset:offset+50});
}
