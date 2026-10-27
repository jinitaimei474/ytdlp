// Same binary/format, fresh outputs, alternating 1/4 workers; no user cookies.
import {spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {performance} from 'node:perf_hooks';
const bin=path.resolve(process.argv[2]),out=path.resolve(process.argv[3]);
const mode=process.argv[4]||'public';
fs.mkdirSync(out,{recursive:true});
function run(exe,args,onLine=()=>{}){
 return new Promise((resolve,reject)=>{
  const start=performance.now();let stdout='',stderr='',tail='';
  const child=spawn(path.join(bin,exe+'.exe'),args,{windowsHide:true});
  const timeout=setTimeout(()=>child.kill(),240000);
  child.stdout.on('data',b=>{stdout+=b;tail+=b;let i;while((i=tail.indexOf('\n'))>=0){onLine(tail.slice(0,i),performance.now()-start);tail=tail.slice(i+1);}});
  child.stderr.on('data',b=>stderr+=b);
  child.on('error',e=>{clearTimeout(timeout);reject(e)});
  child.on('close',code=>{clearTimeout(timeout);resolve({code,seconds:(performance.now()-start)/1000,stdout,stderr})});
 });
}
const rows=[];
const order=mode==='fault'?[1,4]:[1,4,4,1,1,4];
for(const [index,workers] of order.entries()){
 const key=`${mode}-${index+1}-n${workers}`,dir=path.join(out,key);
 fs.mkdirSync(dir); // Refuse to reuse an output and accidentally benchmark a cache/resume.
 const url=mode==='public'?'https://test-streams.mux.dev/x36xhzz/url_6/193039199_mp4_h264_aac_hq_7.m3u8':`http://127.0.0.1:18422/${key}/manifest.m3u8`;
 let downloadStart,downloadEnd,engineElapsed,output;
 const result=await run('yt-dlp',[
  '--ignore-config','--no-plugin-dirs','--no-playlist','--socket-timeout','20','--retries','2','--fragment-retries','2',
  '--no-js-runtimes','--js-runtimes',`deno:${path.join(bin,'deno.exe')}`,'--ffmpeg-location',bin,
  '--concurrent-fragments',String(workers),'--no-continue','--no-overwrites','--newline','--progress','--progress-delta','0.3',
  '--progress-template','download:BENCH_PROGRESS %(progress)j','--print','before_dl:BENCH_START',
  '--print','after_move:BENCH_FILE %(filepath)j','--no-simulate','-f','0','-o',path.join(dir,'media.%(ext)s'),'--',url
 ],(line,ms)=>{if(line.startsWith('BENCH_START'))downloadStart=ms/1000;if(line.startsWith('BENCH_PROGRESS ')){const p=JSON.parse(line.slice(15));if(p.status==='finished'){downloadEnd=ms/1000;engineElapsed=p.elapsed;}}if(line.startsWith('BENCH_FILE '))output=JSON.parse(line.slice(11));});
 fs.writeFileSync(path.join(dir,'engine.log'),result.stdout+'\n'+result.stderr);
 const row={key,workers,exitCode:result.code,wallSeconds:result.seconds,downloadSeconds:engineElapsed??(downloadEnd!=null&&downloadStart!=null?downloadEnd-downloadStart:null),retryMessages:(result.stderr.match(/Retrying|retrying/g)||[]).length};
 if(result.code===0&&output&&fs.existsSync(output)){
  row.bytes=fs.statSync(output).size;
  const probe=await run('ffprobe',['-v','error','-show_entries','format=duration:stream=codec_type,codec_name,width,height,avg_frame_rate','-of','json',output]);
  row.probeCode=probe.code;row.media=JSON.parse(probe.stdout);
  const hash=await run('ffmpeg',['-v','error','-i',output,'-map','0:v:0','-map','0:a:0','-c','copy','-f','streamhash','-hash','sha256','-']);
  row.hashCode=hash.code;row.streamHashes=hash.stdout.trim();
  row.valid=probe.code===0&&hash.code===0&&row.media.streams.some(s=>s.codec_type==='video')&&row.media.streams.some(s=>s.codec_type==='audio');
 }
 if(mode!=='public')row.server=(await (await fetch('http://127.0.0.1:18422/stats')).json())[key];
 rows.push(row);fs.writeFileSync(path.join(out,'results.json'),JSON.stringify(rows,null,2));
 console.log(JSON.stringify({key,seconds:row.wallSeconds,downloadSeconds:row.downloadSeconds,valid:row.valid,peak:row.server?.peak,retries:row.retryMessages}));
}
const reference=rows.find(r=>r.valid)?.streamHashes;
if(!reference||rows.some(r=>!r.valid||r.streamHashes!==reference))throw Error('Media integrity mismatch or download failure');
for(const workers of [1,4]){const a=rows.filter(r=>r.workers===workers).map(r=>r.wallSeconds).sort((a,b)=>a-b);console.log(`N=${workers} success=${a.length}/${order.filter(n=>n===workers).length} medianWall=${a[Math.floor(a.length/2)].toFixed(3)}s`);}
console.log('PASS all runs have identical video and audio packet hashes');
