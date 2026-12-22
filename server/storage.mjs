import {createHash, randomUUID} from 'node:crypto';
import {createWriteStream,readFileSync,mkdirSync,existsSync,renameSync,writeFileSync,rmSync} from 'node:fs';
import {pipeline} from 'node:stream/promises';
import {Transform} from 'node:stream';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const root=fileURLToPath(new URL('.',import.meta.url));
const dir=resolve(process.env.DATA_DIR || resolve(root,'../data'));
const catalog=resolve(dir,'apps.json');
mkdirSync(resolve(dir,'files'),{recursive:true});
if(!existsSync(catalog)) writeFileSync(catalog,readFileSync(resolve(root,'apps.json'),'utf8').replace(/^\uFEFF/,''));
const hash=s=>createHash('sha256').update(s).digest();
const validFile=/^[a-f0-9]{64}\.(exe|msi|msix)$/;
const max=2*1024**3;
function check(test,msg='请求无效',code=400) {
  if(!test) throw Object.assign(Error(msg),{codeNumber:code});
}
function validate(list) {
  check(Array.isArray(list) && list.length<=200,'最多 200 项');
  const ids=new Set();
  return list.map(p=>{
    check(p && typeof p.name==='string' && p.name.trim() && p.name.length<=64,'软件名称无效');
    check(typeof p.id==='string' && /^[a-zA-Z0-9][a-zA-Z0-9.+_-]{0,127}$/.test(p.id),'软件 ID 无效');
    check(!ids.has(p.id.toLowerCase()),'重复 ID '+p.id);
    ids.add(p.id.toLowerCase());
    if(p.url) {
      check(typeof p.url==='string' && /^https:\/\/[^\s]+$/.test(p.url) && p.url.length<=1024,'官网地址须为 HTTPS');
      const u=new URL(p.url);
      check(!u.username && !u.password);
    }
    const item={name:p.name.trim(),id:p.id,url:p.url||'',selected:!!p.selected};
    if(p.file) {
      check(typeof p.file==='string' && validFile.test(p.file) && existsSync(resolve(dir,'files',p.file)),'安装包不存在');
      item.file=p.file;
      item.sha256=p.file.slice(0,64);
    }
    return item;
  });
}
async function upload(req,ext) {
  const tmp=resolve(dir,randomUUID()+'.part');
  const sha=createHash('sha256');
  let bytes=0;
  try {
    const meter=new Transform({transform(chunk,enc,next){
      bytes+=chunk.length;
      if(bytes>max) return next(Error('超过 2 GiB'));
      sha.update(chunk);
      next(null,chunk);
    }});
    await pipeline(req,meter,createWriteStream(tmp,{flags:'wx'}));
    check(bytes>0,'空文件');
    const file=sha.digest('hex')+'.'+ext;
    renameSync(tmp,resolve(dir,'files',file));
    return {file};
  } finally {rmSync(tmp,{force:true});}
}

export {dir,catalog,validFile,max,check,upload};
export function etag(body){
  return '"'+hash(body).toString('hex')+'"';
}
export function publish(raw,expected){
    const items=validate(JSON.parse(raw));
    check(expected===etag(readFileSync(catalog)),'清单已变更，请刷新后重试',409);
    const body=JSON.stringify(items,null,2);
    writeFileSync(catalog+'.tmp',body);
    renameSync(catalog+'.tmp',catalog);
    return {etag:etag(body)};
}
