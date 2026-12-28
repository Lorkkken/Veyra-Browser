// Native form values remain the source of truth for submission and validation.
const VeyraControls=(()=>{
  const element=(tag,cls)=>Object.assign(document.createElement(tag),{className:cls});
  function icon(name){
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 12 12');
    svg.setAttribute('aria-hidden','true');
    const path=document.createElementNS(svg.namespaceURI,'path');
    path.setAttribute('d',name==='check'?'M1.5 6 4.5 9 10.5 3':'M2 4 6 8 10 4');
    svg.append(path);
    return svg;
  }
  const widgets=[],labelOf=input=>input.getAttribute('aria-label')||input.labels?.[0]?.firstChild.textContent.trim()||'Выбор';
  let active,sequence=0;
  class VeyraSelect {
    constructor(source){
      this.source=source;
      const trigger=this.trigger=element('button','v-select');
      trigger.type='button';
      trigger.setAttribute('role','combobox');
      trigger.setAttribute('aria-haspopup','listbox');
      trigger.setAttribute('aria-expanded','false');
      this.label=labelOf(source);
      this.caption=element('span','v-caption');
      trigger.append(this.caption,icon('down'));
      source.hidden=true;
      source.after(trigger);
      const list=this.list=element('div','v-options');
      list.hidden=true;
      list.id='choices-'+(++sequence);
      list.setAttribute('role','listbox');
      list.setAttribute('aria-label',this.label);
      trigger.setAttribute('aria-controls',list.id);
      document.body.append(list);
      trigger.onclick=()=>active===this?this.close():this.open();
      trigger.onkeydown=e=>{
        if(e.key==='Escape'||e.key==='Tab'){
          if(active===this){this.close();if(e.key==='Escape')e.preventDefault()}
          return;
        }
        if(!['ArrowDown','ArrowUp','Enter',' ','Home','End'].includes(e.key))return;
        e.preventDefault();
        if(active!==this){this.open();return}
        if(e.key==='Enter'||e.key===' '){this.choose(this.index);return}
        const last=source.options.length-1,delta=['ArrowUp','End'].includes(e.key)?-1:1;
        let i=e.key==='Home'?0:e.key==='End'?last:this.index+delta;
        while(source.options[i]?.disabled)i+=delta;
        if(i>=0&&i<=last)this.highlight(i);
      };
      list.onmousedown=e=>e.preventDefault();
      list.onclick=e=>{
        const option=e.target.closest('[role=option]');
        if(option)this.choose(Number(option.dataset.index));
      };
      trigger.onblur=()=>this.close();
      source.addEventListener('change',()=>this.sync());
      source.form?.addEventListener('reset',()=>queueMicrotask(()=>this.sync()));
      new MutationObserver(()=>{this.close();this.sync()}).observe(source,{childList:true,subtree:true,attributes:true,characterData:true});
      this.sync();
    }
    sync(){
      const text=this.source.selectedOptions[0]?.label||(this.source.id==='sourceProfile'?'Нет профилей':'Выберите значение');
      if(this.caption.textContent!==text)this.caption.textContent=text;
      this.trigger.setAttribute('aria-label',this.label+' — '+text);
      this.trigger.title=text;
      this.trigger.disabled=this.source.disabled||!this.source.options.length;
    }
    open(){
      active?.close();
      active=this;
      const {list,source,trigger}=this;
      trigger.focus({preventScroll:true});
      list.replaceChildren(...Array.from(source.options,(o,i)=>{
        const item=element('div','v-option');
        item.id=list.id+'-'+i;
        item.dataset.index=i;
        item.title=o.label;
        item.setAttribute('role','option');
        item.setAttribute('aria-disabled',String(o.disabled));
        item.setAttribute('aria-selected',String(o.selected));
        const text=element('span','v-caption');
        text.textContent=o.label;
        item.append(text,icon('check'));
        return item;
      }));
      list.hidden=false;
      list.classList.add('open');
      trigger.setAttribute('aria-expanded','true');
      this.position();
      this.highlight(Math.max(0,source.selectedIndex));
    }
    position(){
      const {list,trigger}=this,rect=trigger.getBoundingClientRect();
      const width=document.documentElement.clientWidth;
      const below=innerHeight-rect.bottom-12,above=rect.top-12;
      const up=below<Math.min(298,10+32*list.children.length)&&above>below;
      Object.assign(list.style,{
        minWidth:Math.min(width-16,rect.width)+'px',maxHeight:Math.max(32,Math.min(298,up?above:below))+'px',
        top:up?'auto':rect.bottom+4+'px',bottom:up?innerHeight-rect.top+4+'px':'auto',
        left:'0px'
      });
      const aligned=rect.left+list.offsetWidth<=width-8?rect.left:rect.right-list.offsetWidth;
      list.style.left=Math.max(8,aligned)+'px';
    }
    highlight(i){
      const item=this.list.children[i];
      if(!item)return;
      this.index=i;
      this.list.querySelector('.cursor')?.classList.remove('cursor');
      item.classList.add('cursor');
      this.trigger.setAttribute('aria-activedescendant',item.id);
      const top=item.offsetTop-4;
      this.list.scrollTop=Math.max(top+40-this.list.clientHeight,Math.min(top,this.list.scrollTop));
    }
    choose(i){
      const {source}=this;
      if(!source.options[i]||source.options[i].disabled)return;
      this.close();
      if(source.selectedIndex===i)return;
      source.selectedIndex=i;
      this.sync();
      for(const type of ['input','change'])source.dispatchEvent(new Event(type,{bubbles:true}));
    }
    close(){
      if(active!==this)return;
      active=null;
      this.trigger.setAttribute('aria-expanded','false');
      this.trigger.removeAttribute('aria-activedescendant');
      this.list.classList.remove('open');
      const list=this.list;
      setTimeout(()=>{if(active!==this)list.hidden=true},120);
    }
  }
  class VeyraSlider {
    constructor(range){
      const label=labelOf(range),box=element('span','v-slider'),track=element('span','v-track');
      const field=element('span','v-value'),number=element('input','v-number');
      range.before(box);
      box.append(track,field);
      track.append(range);
      number.type='number';
      for(const key of ['min','max','step'])number[key]=range[key]||'1';
      const unit=range.dataset.unit||'';
      number.setAttribute('aria-label',label+' '+unit);
      field.append(number,unit);
      this.sync=()=>{
        track.style.setProperty('--value',(100*(range.valueAsNumber-range.min)/(range.max-range.min))+'%');
        number.value=range.value;
        range.setAttribute('aria-valuetext',range.value+' '+unit);
      };
      range.addEventListener('input',this.sync);
      number.onblur=()=>{
        const previous=range.value;
        // The range's value sanitization clamps and rounds to the nearest step.
        if(Number.isFinite(number.valueAsNumber))range.value=number.value;
        this.sync();
        if(previous!==range.value)range.dispatchEvent(new Event('input',{bubbles:true}));
      };
      number.onkeydown=e=>{
        if(e.key==='Enter'){e.preventDefault();number.blur()}
        if(e.key==='Escape'){this.sync();number.blur()}
      };
      this.sync();
    }
  }
  class VeyraCheckbox{
    constructor(input,cls='v-check'){
      const box=element('span',cls),shape=element('span','v-shape');
      input.before(box);box.append(input,shape);
      if(cls==='v-check')shape.append(icon('check'));
    }
  }
  class VeyraSwitch extends VeyraCheckbox{
    constructor(input){super(input,'v-switch');input.setAttribute('role','switch')}
  }
  document.addEventListener('pointerdown',e=>{
    if(active&&!active.trigger.contains(e.target)&&!active.list.contains(e.target))active.close();
  },true);
  window.addEventListener('blur',()=>active?.close());
  window.addEventListener('resize',()=>active?.position());
  document.addEventListener('scroll',e=>{if(active&&e.target!==active.list)active.close()},true);
  function mount(){
    for(const source of document.querySelectorAll('select'))widgets.push(new VeyraSelect(source));
    for(const range of document.querySelectorAll('input[type=range]'))widgets.push(new VeyraSlider(range));
    for(const input of document.querySelectorAll('input[type=checkbox]')){
      if(input.closest('#clear,#importBox'))new VeyraCheckbox(input);
      else new VeyraSwitch(input);
    }
    for(const input of document.querySelectorAll('input[type=radio]'))new VeyraCheckbox(input,'v-radio');
  }
  return {mount,sync:()=>widgets.forEach(w=>w.sync())};
})();
