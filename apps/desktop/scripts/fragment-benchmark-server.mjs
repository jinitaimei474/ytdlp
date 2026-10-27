// Local-only, original HLS fixture. Delay is artificial and must be disclosed.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
const root=path.resolve(process.argv[2]);
const stats={};
http.createServer((req,res)=>{
  const url=new URL(req.url,'http://127.0.0.1');
  if(url.pathname==='/stats'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(stats));return;}
  const match=url.pathname.match(/^\/([a-z0-9-]+)\/(manifest\.m3u8|seg\d+\.ts)$/);
  if(!match){res.writeHead(404);res.end();return;}
  const [,run,file]=match;
  const s=stats[run]??={active:0,peak:0,requests:0,finished:0,failures:0,bytes:0};
  if(file==='manifest.m3u8'){res.setHeader('Content-Type','application/vnd.apple.mpegurl');res.end(fs.readFileSync(path.join(root,file)));return;}
  s.active++;s.peak=Math.max(s.peak,s.active);s.requests++;
  res.once('close',()=>s.active--);
  const delay=run.startsWith('cancel')?1000:200;
  setTimeout(()=>{
    if(res.destroyed)return;
    if(run.startsWith('fault')&&file==='seg003.ts'&&!s.failures){s.failures++;res.writeHead(503);res.end('one transient fixture failure');return;}
    const data=fs.readFileSync(path.join(root,file));
    res.writeHead(200,{'Content-Type':'video/mp2t','Content-Length':data.length});
    res.end(data);s.finished++;s.bytes+=data.length;
  },delay);
}).listen(18422,'127.0.0.1',()=>console.log('Original HLS fixture: localhost:18422; artificial fragment latency 200ms'));
