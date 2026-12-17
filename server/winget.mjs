import {execFile} from 'node:child_process';
import {readFile,writeFile,rename,stat,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';
import {dir,check} from './storage.mjs';

const cache=join(dir,'winget.json');
const script=fileURLToPath(new URL('./winget.py',import.meta.url));
const day=86400000;
let current,refreshing,retryAfter=0;
const normalize=s=>s.toLowerCase().normalize('NFKC').replace(/[\s._-]+/g,'');

function parse(raw,time){
  const rows=JSON.parse(raw);
  if(!Array.isArray(rows)||!rows.length) throw Error('Missing WinGet entries');
  return {time,entries:rows.map(({id,name,moniker})=>({
    id,name,keys:[name,id,moniker||'',id.split('.').at(-1)].map(normalize)
  }))};
}
async function refresh(){
  const python=process.platform==='win32'?'python':'python3';
  const {stdout}=await promisify(execFile)(python,[script],{
    timeout:120000,maxBuffer:16*1024*1024,windowsHide:true
  });
  const index=parse(stdout,Date.now());
  const tmp=cache+'.tmp';
  try{
    await writeFile(tmp,stdout);
    await rename(tmp,cache);
    current=index;
  }finally{await rm(tmp,{force:true});}
}
async function load(){
  if(!current){
    try{current=parse(await readFile(cache,'utf8'),(await stat(cache)).mtimeMs);}
    catch{ /* First lookup downloads the index. */ }
  }
  if((!current||Date.now()-current.time>day)&&Date.now()>retryAfter){
    if(!refreshing)refreshing=refresh().catch(e=>{
      retryAfter=Date.now()+300000;
      console.error('WinGet refresh failed:',e.message);
    }).finally(()=>{refreshing=null;});
    if(!current)await refreshing;
  }
  check(current,'WinGet 索引暂时不可用，请稍后重试或手动填写 ID',503);
  return current;
}
export async function searchWinGet(query){
  const q=normalize(query||'');
  check(q.length>=2&&q.length<=128,'请输入 2 到 128 个有效字符');
  const {entries,time}=await load();
  const hits=[];
  for(const {id,name,keys} of entries){
    const rank=keys.includes(q)?0:keys.some(k=>k.startsWith(q))?1:keys.some(k=>k.includes(q))?2:-1;
    if(rank>=0)hits.push({id,name,rank});
  }
  hits.sort((a,b)=>a.rank-b.rank||a.id.length-b.id.length||a.id.localeCompare(b.id));
  return {updated:time,total:hits.length,items:hits.slice(0,30).map(({id,name})=>({id,name}))};
}
