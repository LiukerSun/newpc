import http from 'node:http';
import {createHash, timingSafeEqual, randomUUID, scrypt} from 'node:crypto';
import {promisify} from 'node:util';
import {createReadStream,createWriteStream,readFileSync,mkdirSync,existsSync,statSync,renameSync,writeFileSync,rmSync} from 'node:fs';
import {pipeline} from 'node:stream/promises';
import {Transform} from 'node:stream';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const root=fileURLToPath(new URL('.',import.meta.url));
const dir=resolve(process.env.DATA_DIR || resolve(root,'data'));
const catalog=resolve(dir,'apps.json');
const password=process.env.ADMIN_PASSWORD;
const stored=process.env.ADMIN_SCRYPT;
if (stored && !/^[a-f0-9]{32}:[a-f0-9]{64}$/.test(stored)) throw Error('Invalid ADMIN_SCRYPT');
if (!stored && (!password || password.length<16)) throw Error('Set ADMIN_PASSWORD (minimum 16 characters)');
mkdirSync(resolve(dir,'files'),{recursive:true});
if(!existsSync(catalog)) writeFileSync(catalog,readFileSync(resolve(root,'apps.json'),'utf8').replace(/^\uFEFF/,''));
const hash=s=>createHash('sha256').update(s).digest();
const derive=promisify(scrypt);
const auth=stored?null:hash('Basic '+Buffer.from('admin:'+password).toString('base64'));
async function authorized(header=''){
  if(!stored) return timingSafeEqual(auth,hash(header));
  if(!header.startsWith('Basic ') || header.length>2048) return false;
  const value=Buffer.from(header.slice(6),'base64').toString('utf8');
  if(!value.startsWith('admin:')) return false;
  const [salt,key]=stored.split(':');
  return timingSafeEqual(Buffer.from(key,'hex'),await derive(value.slice(6),salt,32));
}
const validFile=/^[a-f0-9]{64}\.(exe|msi)$/;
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
const server=http.createServer(async(req,res)=>{
  res.setHeader('X-Content-Type-Options','nosniff');
  res.setHeader('Cache-Control','no-store');
  res.setHeader('Content-Type','application/json; charset=utf-8');
  res.setHeader('Content-Security-Policy',"default-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'");
  const path=req.url;
  try {
    if(req.method==='GET') {
      if(path==='/') { res.setHeader('Content-Type','text/html; charset=utf-8'); return res.end('<title>NewPC</title><h1>NewPC</h1><a href=./NewPC.exe>下载 Windows 启动器</a>'); }
      if(path==='/admin/') return res.writeHead(302,{Location:'../admin'}).end();
      if(path==='/apps.json') {
        const body=readFileSync(catalog);
        res.setHeader('ETag','"'+hash(body).toString('hex')+'"');
        return res.end(body);
      }
      if(path.startsWith('/files/') && validFile.test(path.slice(7))) {
        const filename=resolve(dir,path.slice(1));
        check(existsSync(filename),'未找到',404);
        res.setHeader('Content-Type','application/octet-stream');
        res.setHeader('Content-Length',statSync(filename).size);
        return await pipeline(createReadStream(filename),res);
      }
      if(path==='/NewPC.exe' && existsSync(resolve(root,'NewPC.exe'))) {
        res.setHeader('Content-Type','application/octet-stream');
        return res.end(readFileSync(resolve(root,'NewPC.exe')));
      }
    }
    check(path.startsWith('/admin'),'未找到',404);
    if(!await authorized(req.headers.authorization)) {
      res.setHeader('WWW-Authenticate','Basic realm="NewPC"');
      return res.writeHead(401).end();
    }
    if(req.method==='GET' && ['/admin','/admin/','/admin.js'].includes(path)){
      const js=path==='/admin.js';
      res.setHeader('Content-Type',(js?'text/javascript':'text/html')+'; charset=utf-8');
      return res.end(readFileSync(resolve(root,js?'admin.js':'admin.html')));
    }
    check(req.method==='POST' && req.headers['x-newpc']==='1','禁止访问',403);
    const match=path.match(/^\/admin\/upload\/(exe|msi)$/);
    if(match) {
      check(Number(req.headers['content-length'])<=max,'最大 2 GiB',413);
      return res.end(JSON.stringify(await upload(req,match[1])));
    }
    check(path==='/admin/save');
    let raw='';
    req.setEncoding('utf8');
    for await(const chunk of req){raw+=chunk;check(raw.length<524288,'清单过大');}
    const items=validate(JSON.parse(raw));
    check(req.headers['if-match']==='"'+hash(readFileSync(catalog)).toString('hex')+'"','清单已变更，请刷新后重试',409);
    const body=JSON.stringify(items,null,2);
    writeFileSync(catalog+'.tmp',body);
    renameSync(catalog+'.tmp',catalog);
    res.end(JSON.stringify({etag:'"'+hash(body).toString('hex')+'"'}));
  }catch(e){
    if(res.headersSent || res.destroyed) return;
    res.writeHead(e.codeNumber||400).end(JSON.stringify({error:e.codeNumber?e.message:'操作失败，请检查数据及磁盘空间'}));
  }
});
server.requestTimeout=3600000;
server.listen(Number(process.env.PORT||8787),'127.0.0.1');
