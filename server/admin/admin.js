const el=s=>document.querySelector(s);
const statusLine=el('#status'), add=el('#add'), save=el('#save');
let etag,dirty=false,pending=0;
const items=new Map();
const search=el('#search');
function filter(){
  const q=search.value.trim().toLowerCase();
  let shown=0,selected=0;
  for(const [tr,p] of items){
    tr.hidden=![p.name,p.id].join(' ').toLowerCase().includes(q);
    if(!tr.hidden)shown++;
    if(p.selected)selected++;
  }
  el('#count').textContent=(q?'匹配 '+shown+' 项 · ':'')+'共 '+items.size+' 项 · 默认选中 '+selected+' 项';
  el('#empty').hidden=shown>0;
  el('#empty').textContent=items.size?'没有匹配的软件':'点击右上角“添加软件”开始配置';
}
search.oninput=filter;
function change(){
  dirty=true;
  statusLine.textContent=pending?'正在上传 '+pending+' 个安装包，请勿刷新':'有未发布的更改';
  save.disabled=!!pending;
}
window.onbeforeunload=e=>{if(dirty){e.preventDefault();e.returnValue='';}};
async function post(path,body){
  const r=await fetch('./admin/'+path,{method:'POST',body,headers:{'X-NewPC':'1','If-Match':etag}});
  const result=await r.json();
  if(!r.ok)throw Error(result.error||'请求失败');
  return result;
}
function upload(f,ext,report){
  return new Promise((resolve,reject)=>{
    const xhr=new XMLHttpRequest();
    xhr.upload.onprogress=e=>report(e.loaded);
    xhr.upload.onload=()=>report(f.size);
    xhr.onerror=()=>reject(Error('网络中断，请重试'));
    xhr.onabort=()=>reject(Error('上传已取消'));
    xhr.onload=()=>{
      const data=xhr.response;
      if(xhr.status===200 && data?.file)resolve(data.file);
      else reject(Error(data?.error||'服务器响应异常（HTTP '+xhr.status+'）'));
    };
    xhr.open('POST','./admin/upload/'+ext);
    xhr.responseType='json';
    xhr.setRequestHeader('X-NewPC','1');
    xhr.send(f);
  });
}
function row(p){
  const card=el('template').content.firstElementChild.cloneNode(true);
  const get=s=>card.querySelector(s);
  for(const field of card.querySelectorAll('[data-key]')){
    const key=field.dataset.key;
    field.value=p[key]||'';
    field.oninput=()=>{p[key]=field.value.trim();change();};
  }
  const check=get('[type=checkbox]');
  get('.lookup').onclick=()=>openFinder(card);
  check.checked=p.selected;
  check.onchange=()=>{p.selected=check.checked;change();filter();};
  const note=get('small'),file=get('[type=file]');
  const meter=get('progress'),detail=get('.detail');
  get('.pick').onclick=()=>file.click();
  function show(){
    note.textContent=p.file?'服务器 · '+p.file.split('.').pop().toUpperCase():'WinGet';
    note.classList.toggle('hosted',!!p.file);
    get('.pick').textContent=p.file?'替换':'上传';
    note.title=p.file||'';
    get('.reset').hidden=!p.file;
  }
  show();
  get('.reset').onclick=()=>{delete p.file;delete p.sha256;detail.hidden=true;show();change();};
  get('.remove').onclick=()=>{items.delete(card);card.remove();change();filter();};
  file.onchange=async()=>{
    const f=file.files[0];
    if(!f)return;
    const ext=f.name.split('.').pop().toLowerCase();
    file.value='';
    if(!['exe','msi','msix'].includes(ext)||!f.size||f.size>2**31)return alert('请选择不超过 2 GiB 的 EXE、MSI 或 MSIX');
    pending++;change();
    for(const control of card.querySelectorAll('input,button'))control.disabled=true;
    meter.hidden=detail.hidden=false;
    meter.max=f.size;
    meter.setAttribute('aria-label',(p.name||f.name)+' 上传进度');
    detail.title=f.name;
    detail.className='detail';
    const size=n=>(n/1048576).toFixed(2);
    function report(bytes){
      meter.value=bytes;
      note.textContent=bytes>=f.size?'等待服务器确认':('上传 '+Math.floor(bytes/f.size*100)+'%');
      detail.textContent=size(bytes)+' / '+size(f.size)+' MiB';
    }
    report(0);
    try{
      p.file=await upload(f,ext,report);
      detail.classList.add('success');
      detail.textContent='已上传 '+size(f.size)+' MiB · 待发布';
    }catch(e){
      detail.classList.add('error');
      detail.textContent='上传失败，原来源保留。'+e.message;
    }finally{
      meter.hidden=true;
      for(const control of card.querySelectorAll('input,button'))control.disabled=false;
      pending--;show();change();
    }
  };
  items.set(card,p);
  el('#list').append(card);
  return card;
}
function addRow(item){
  search.value='';
  const tr=row(item);
  filter();
  tr.scrollIntoView({block:'nearest'});
  tr.querySelector('input').focus();
  change();
}
add.onclick=()=>addRow({selected:false});
const finder=el('#finder'),query=el('#query'),results=el('#results'),hint=el('#hint');
let targetRow,timer,request;
function cancelSearch(){
  clearTimeout(timer);
  request?.abort();
}
function openFinder(tr){
  targetRow=tr;
  const item=items.get(tr);
  query.value=item?.name||item?.id||'';
  el('#finderTitle').textContent=tr?'查找并填入软件 ID':'搜索 WinGet 软件库';
  finder.showModal();
  query.select();
  lookup();
}
el('#lookup').onclick=()=>openFinder(null);
el('#close').onclick=()=>finder.close();
finder.onclose=cancelSearch;
query.oninput=()=>{
  cancelSearch();
  results.replaceChildren();
  hint.textContent='输入至少两个字符，按名称、别名或 ID 搜索';
  timer=setTimeout(lookup,350);
};
el('.findbar').onsubmit=e=>{e.preventDefault();lookup();};
function resultRow({id,name}){
  const hit=document.createElement('div');
  hit.className='hit';
  const meta=document.createElement('div'),code=document.createElement('code');
  code.textContent=id;
  meta.append(name,code);
  const copy=document.createElement('button'),use=document.createElement('button');
  copy.textContent='复制 ID';
  copy.onclick=async()=>{
    try{await navigator.clipboard.writeText(id);copy.textContent='已复制';}
    catch{window.getSelection().selectAllChildren(code);hint.textContent='已选中 ID，请手动复制';}
  };
  const exists=[...items.entries()].some(([tr,p])=>tr!==targetRow&&p.id?.toLowerCase()===id.toLowerCase());
  const supported=/^[a-zA-Z0-9][a-zA-Z0-9.+_-]{0,127}$/.test(id);
  use.disabled=exists||!supported;
  use.textContent=exists?'已在清单':!supported?'仅可复制':targetRow?'填入 ID':'添加';
  use.onclick=()=>{
    const p=items.get(targetRow);
    if(p?.file&&p.id!==id&&!confirm('此行已上传安装包。修改 ID 可能改变静默安装参数，确认保留安装包并修改 ID 吗？'))return;
    finder.close();
    if(!p){addRow({id,name:name.slice(0,64),selected:false});return;}
    p.id=id;
    if(!p.name)p.name=name.slice(0,64);
    targetRow.querySelector('[data-key=name]').value=p.name;
    targetRow.querySelector('[data-key=id]').value=id;
    search.value='';
    filter();
    change();
  };
  hit.append(meta,copy,use);
  return hit;
}
async function lookup(){
  cancelSearch();
  results.replaceChildren();
  const q=query.value.trim();
  if(q.length<2){hint.textContent='输入至少两个字符，按名称、别名或 ID 搜索';return;}
  request=new AbortController();
  const {signal}=request;
  hint.textContent='正在查询 WinGet 索引…';
  try{
    const r=await fetch('./admin/winget?q='+encodeURIComponent(q),{signal});
    if(r.status===401)throw Error('登录已过期，请重新登录');
    const data=await r.json();
    if(signal.aborted)return;
    if(!r.ok)throw Error(data.error||'查询失败');
    const message=data.total?'找到 '+data.total+' 项'+(data.total>data.items.length?'，显示前 '+data.items.length+' 项':''):'没有匹配项，请尝试英文名或其他关键词';
    hint.textContent=message+' · 索引更新于 '+new Date(data.updated).toLocaleDateString();
    results.replaceChildren(...data.items.map(resultRow));
    results.scrollTop=0;
  }catch(e){if(!signal.aborted)hint.textContent=e.message;}
}
save.onclick=async()=>{
  el('main').inert=true;
  try{
    const result=await post('save',JSON.stringify([...items.values()]));
    for(const label of document.querySelectorAll('.detail.success'))label.hidden=true;
    etag=result.etag;dirty=false;statusLine.textContent='已发布 · '+items.size+' 项';
  }catch(e){statusLine.textContent=e.message;}
  finally{el('main').inert=false;filter();}
};
(async()=>{
  const r=await fetch('./apps-v2.json');
  etag=r.headers.get('etag');
  (await r.json()).forEach(row);
  filter();
  el('#lookup').disabled=add.disabled=save.disabled=false;
  statusLine.textContent='当前已发布 '+items.size+' 项';
})().catch(e=>statusLine.textContent='读取失败 · '+e.message);
