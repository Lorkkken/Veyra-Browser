function displayTime(root,home,changed) {
  const clock=root.querySelector('time'), date=root.querySelector('.date');
  const now=new Date();
  clock.hidden=!home.clock;
  clock.style.fontSize=home.size+'px';
  clock.style.color=home.color;
  if(!changed||changed==='twelve')clock.textContent=now.toLocaleTimeString(home.twelve?'en-US':'ru-RU',{hour:'2-digit',minute:'2-digit',hour12:home.twelve});
  date.hidden=!home.date;
  if(!changed||changed==='format')date.textContent=home.format==='iso'
    ? [now.getFullYear(),String(now.getMonth()+1).padStart(2,'0'),String(now.getDate()).padStart(2,'0')].join('-')
    : now.toLocaleDateString('ru-RU',home.format==='long'?{weekday:'long',day:'numeric',month:'long'}:{dateStyle:'short'});
}

function displayHome(root,home,image,changed) {
  if(!changed||['clock','twelve','size','color','date','format'].includes(changed))displayTime(root,home,changed);
  if(!changed||changed==='show-search')
  root.querySelector('.query').hidden=!home.search;
  if(!changed||changed==='links')root.querySelector('.links-home').replaceChildren(...home.links.map(({title,url})=>{
    const a=document.createElement('a');
    a.textContent=title;
    if(root===document.body)a.href=url;
    return a;
  }));
  if(changed&&!['dim','background','image'].includes(changed))return;
  root.style.backgroundColor=home.image?'hsl(0 0% '+(100-home.dim)+'%)':home.background;
  if(changed==='dim')return;
  root.style.backgroundImage=home.image && image ? 'url("'+image+'")':'';
  root.style.backgroundBlendMode=home.image?'multiply':'normal';

  root.classList.toggle('wallpaper',Boolean(home.image||home.background));
}
