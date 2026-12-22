import {releases,verify} from './releases.mjs';
import {config} from './config.mjs';
import http from 'node:http';
import {createReadStream,readFileSync,existsSync,statSync} from 'node:fs';
import {pipeline} from 'node:stream/promises';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {authorized} from './auth.mjs';
import {searchWinGet} from './winget.mjs';
import {dir,catalog,validFile,max,check,upload,etag,publish} from './storage.mjs';

const root=fileURLToPath(new URL('.',import.meta.url));
const refresh=releases(dir,config.repo,process.env.NEWPC_RELEASE_TOKEN);
async function latest(){
  if(config.releaseFile){
    try{
      const saved=JSON.parse(readFileSync(config.releaseFile,'utf8'));
      return verify(saved,Buffer.from(saved.bytes,'base64'));
    }catch{ /* Use the regular release source if the local mirror is unavailable. */ }
  }
  return refresh();
}
const server=http.createServer(async(req,res)=>{
  res.setHeader('X-Content-Type-Options','nosniff');
  res.setHeader('Cache-Control','no-store');
  res.setHeader('Content-Type','application/json; charset=utf-8');
  res.setHeader('Content-Security-Policy',"default-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'");
  const path=req.url;
  try {
    const codex=resolve(dir,'Codex-26.1215.2850.0-x64.msix');
    if(path==='/Codex-26.1215.2850.0-x64.msix' && ['GET','HEAD'].includes(req.method)){
      check(existsSync(codex),'MSIX unavailable',404);
      const {size}=statSync(codex);
      const range=/^bytes=(\d+)-(\d*)$/.exec(req.headers.range||'');
      const start=range?Number(range[1]):0;
      const end=range?.[2]?Math.min(Number(range[2]),size-1):size-1;
      if(start>end)return res.writeHead(416,{'Content-Range':'bytes */'+size}).end();
      res.setHeader('Content-Type','application/msix');
      res.setHeader('Content-Disposition','attachment; filename="Codex-26.1215.2850.0-x64.msix"');
      res.setHeader('Accept-Ranges','bytes');
      res.setHeader('Content-Length',end-start+1);
      if(range){
        res.statusCode=206;
        res.setHeader('Content-Range','bytes '+start+'-'+end+'/'+size);
      }
      if(req.method==='HEAD')return res.end();
      return await pipeline(createReadStream(codex,{start,end}),res);
    }
    if(req.method==='GET') {
      if(path==='/') { res.setHeader('Content-Type','text/html; charset=utf-8'); return res.end('<title>NewPC</title><h1>NewPC</h1><a href=./NewPC.exe>下载 Windows 启动器</a>'+(existsSync(codex)?'<p><a href=./Codex-26.1215.2850.0-x64.msix>Codex / ChatGPT Desktop (Windows x64 MSIX, 26.1215.2850.0)</a></p>':'')); }
      if(path==='/admin/') return res.writeHead(302,{Location:'../admin'}).end();
      if(path==='/apps.json'||path==='/apps-v2.json') {
        const body=readFileSync(catalog);
        res.setHeader('ETag',etag(body));
        if(path==='/apps.json'){
          const legacy=JSON.parse(body).filter(p=>!p.file?.endsWith('.msix'));
          if(legacy.length!==JSON.parse(body).length)res.setHeader('ETag',etag(JSON.stringify(legacy)));
          return res.end(JSON.stringify(legacy));
        }
        return res.end(body);
      }
      if(path.startsWith('/files/') && validFile.test(path.slice(7))) {
        const filename=resolve(dir,path.slice(1));
        check(existsSync(filename),'未找到',404);
        res.setHeader('Content-Type','application/octet-stream');
        res.setHeader('Content-Length',statSync(filename).size);
        return await pipeline(createReadStream(filename),res);
      }
      if(path==='/NewPC.exe' || path==='/NewPCSetup.exe' || path==='/release.json'){
        const release=await latest();
        if(path==='/release.json'){
          if(!release) return res.writeHead(503).end('{}');
          return res.end(JSON.stringify({tag:release.tag,digest:release.digest}));
        }
        const local=resolve(root,'../NewPC.exe');
        check(release || existsSync(local),'Launcher unavailable',503);
        res.setHeader('Content-Type','application/octet-stream');
        res.setHeader('Content-Disposition','attachment; filename="'+path.slice(1)+'"');
        return res.end(release?.bytes ?? readFileSync(local));
      }
    }
    check(path.startsWith('/admin'),'未找到',404);
    if(!await authorized(req.headers.authorization)) {
      res.setHeader('WWW-Authenticate','Basic realm="NewPC"');
      return res.writeHead(401).end();
    }
    if(req.method==='GET' && path.startsWith('/admin/winget?')){
      const query=new URLSearchParams(path.slice(path.indexOf('?')+1));
      return res.end(JSON.stringify(await searchWinGet(query.get('q'))));
    }
    if(req.method==='GET' && ['/admin','/admin/','/admin.js'].includes(path)){
      const js=path==='/admin.js';
      res.setHeader('Content-Type',(js?'text/javascript':'text/html')+'; charset=utf-8');
      return res.end(readFileSync(resolve(root,'admin',js?'admin.js':'admin.html')));
    }
    check(req.method==='POST' && req.headers['x-newpc']==='1','禁止访问',403);
    const match=path.match(/^\/admin\/upload\/(exe|msi|msix)$/);
    if(match) {
      check(Number(req.headers['content-length'])<=max,'最大 2 GiB',413);
      return res.end(JSON.stringify(await upload(req,match[1])));
    }
    check(path==='/admin/save');
    let raw='';
    req.setEncoding('utf8');
    for await(const chunk of req){raw+=chunk;check(raw.length<524288,'清单过大');}
    res.end(JSON.stringify(publish(raw,req.headers['if-match'])));
  }catch(e){
    if(res.headersSent || res.destroyed) return;
    res.writeHead(e.codeNumber||400).end(JSON.stringify({error:e.codeNumber?e.message:'操作失败，请检查数据及磁盘空间'}));
  }
});
server.requestTimeout=3600000;
server.listen(config.port,config.host);
