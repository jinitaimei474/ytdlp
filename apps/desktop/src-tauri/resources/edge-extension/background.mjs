import {sites,belongsTo,scopedCookies} from './core.mjs';
const host='app.flowvideo.bridge';let port=null,timer=null,inflight=false,pending=false;
let enabled=[],lastAttempt=0,request='';
async function status(text){await chrome.storage.local.set({connection:text,lastAttempt:Date.now()});}
async function profile(){let v=await chrome.storage.local.get('profile');if(!v.profile){v.profile=crypto.randomUUID();await chrome.storage.local.set(v)}return v.profile;}
async function sync(){
 if(inflight){pending=true;return}inflight=true;
 try{
  if(!port)connect();if(!port)return;
  const id=await profile(),currentRequest=request,currentPort=port;
  // Each query is domain-scoped. Never request the entire browser cookie jar.
  for(const site of enabled){const list=await chrome.cookies.getAll({domain:sites[site]});if(port!==currentPort)return;currentPort.postMessage({v:1,type:'sync',profile:id,site,cookies:scopedCookies(site,list),request:currentRequest});}
 }catch{await status('连接或站点权限不可用，请检查扩展权限与软件安装');}
 finally{inflight=false;if(pending){pending=false;schedule();}}
}
function schedule(){clearTimeout(timer);timer=setTimeout(sync,500);}
function connect(){
 if(port||Date.now()-lastAttempt<3000)return;lastAttempt=Date.now();
 try{
  port=chrome.runtime.connectNative(host);
  const currentPort=port;
  port.onMessage.addListener(async msg=>{
   if(port!==currentPort)return;
   if(msg.type==='refresh'){enabled=(msg.sites||[]).filter(s=>sites[s]);request=msg.request||'';const state=await chrome.storage.local.get('pairRequested');if(state.pairRequested){currentPort.postMessage({v:1,type:'pair',profile:await profile()});await chrome.storage.local.set({pairRequested:false});}schedule();}
   else if(msg.type==='ack')status('已连接流光 · 会话已同步');
   else if(msg.type==='error')status(msg.message||'本地同步失败');
  });
  port.onDisconnect.addListener(()=>{const ignored=chrome.runtime.lastError;if(port!==currentPort)return;port=null;enabled=[];status('未连接流光，请安装新版并检查 Edge 连接设置');});
 }catch{port=null;status('无法连接本地应用');}
}
chrome.cookies.onChanged.addListener(({cookie})=>{if(Object.values(sites).some(root=>belongsTo(cookie.domain.replace(/^\./,''),root)))schedule();});
chrome.alarms.onAlarm.addListener(a=>{if(a.name==='sync'){connect();schedule();}});
chrome.runtime.onMessage.addListener((msg,_sender,reply)=>{
 if(msg?.type==='refresh'){connect();schedule();reply({ok:true});}
 if(msg?.type==='new-profile'){profile().then(async()=>{await chrome.storage.local.set({profile:crypto.randomUUID(),pairRequested:true});const old=port;port=null;enabled=[];if(old)old.disconnect();lastAttempt=0;connect();});reply({ok:true});}
});
chrome.runtime.onInstalled.addListener(()=>{chrome.alarms.create('sync',{periodInMinutes:1});connect();});
chrome.runtime.onStartup.addListener(()=>{chrome.alarms.create('sync',{periodInMinutes:1});connect();});
chrome.alarms.create('sync',{periodInMinutes:1});connect();
