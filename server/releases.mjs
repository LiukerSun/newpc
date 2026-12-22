import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync,renameSync} from 'node:fs';
import {join} from 'node:path';

const max=16*1024*1024;
export function verify({tag,digest,size},bytes){
  if(!/^v\d+\.\d+\.\d+-build\.\d+\.\d+$/.test(tag) ||
     bytes.length!==size || size>max || bytes.toString('ascii',0,2)!=='MZ' ||
     'sha256:'+createHash('sha256').update(bytes).digest('hex')!==digest)
    throw Error('Invalid NewPC release');
  return {tag,digest,size,bytes};
}

export function releases(dir,repository,token,request=fetch){
  // The configured value is a repository name only. The authenticated
  // request always starts at GitHub, never a configurable HTTP host.
  const repo='https://api.github.com/repos/'+repository+'/releases';
  if(token&&!repository)console.warn('Set NEWPC_RELEASE_REPO to enable release refresh');
  const file=join(dir,'launcher-cache.json');
  let current,pending,next=0;
  if(token){
    try {
      const saved=JSON.parse(readFileSync(file,'utf8'));
      current=verify(saved,Buffer.from(saved.bytes,'base64'));
    } catch { /* Missing or invalid cache. */ }
  }
  async function get(path,Accept){
    const response=await request(repo+path,{
      headers:{Authorization:'Bearer '+token,Accept},
      signal:AbortSignal.timeout(10000)
    });
    if(!response.ok) throw Error('GitHub HTTP '+response.status);
    return response;
  }
  async function refresh(){
    const release=await (await get('/latest','application/vnd.github+json')).json();
    const asset=release.assets.find(a=>a.name==='NewPC.exe');
    if(release.draft || release.prerelease || !Number.isSafeInteger(asset?.id) ||
       !(asset.size>0 && asset.size<=max)) throw Error('Missing release asset');
    const meta={tag:release.tag_name,digest:asset.digest,size:asset.size};
    if(current && current.digest===meta.digest && current.tag===meta.tag) return;
    const response=await get('/assets/'+asset.id,'application/octet-stream');
    const chunks=[];
    let length=0;
    for await(const chunk of response.body){
      length+=chunk.length;
      if(length>asset.size) throw Error('Oversized release');
      chunks.push(chunk);
    }
    const checked=verify(meta,Buffer.concat(chunks));
    writeFileSync(file+'.tmp',JSON.stringify({...meta,bytes:checked.bytes.toString('base64')}),{mode:0o600});
    renameSync(file+'.tmp',file);
    current=checked;
  }
  return async ()=>{
    if(token && repository && Date.now()>=next){
      pending??=refresh().catch(()=>console.warn('NewPC release refresh failed, using fallback'))
        .finally(()=>{next=Date.now()+60000; pending=null;});
      await pending;
    }
    return current;
  };
}
