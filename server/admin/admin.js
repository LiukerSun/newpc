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
  check.checked=p.selected;
  check.onchange=()=>{p.selected=check.checked;change();filter();};
  const note=get('small'),file=get('[type=file]');
  const meter=get('progress'),detail=get('.detail');
  get('.pick').onclick=()=>file.click();
  function show(){
    note.textContent=p.file?'服务器 · '+p.file.slice(-3).toUpperCase():'WinGet';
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
    if(!['exe','msi'].includes(ext)||!f.size||f.size>2**31)return alert('请选择不超过 2 GiB 的 EXE 或 MSI');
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
add.onclick=()=>{
  search.value='';
  const tr=row({selected:false});
  filter();
  tr.scrollIntoView({block:'nearest'});
  tr.querySelector('input').focus();
  change();
};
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
  const r=await fetch('./apps.json');
  etag=r.headers.get('etag');
  (await r.json()).forEach(row);
  filter();
  add.disabled=save.disabled=false;
  statusLine.textContent='当前已发布 '+items.size+' 项';
})().catch(e=>statusLine.textContent='读取失败 · '+e.message);
