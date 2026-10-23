// Actual Edge extension + installed native host, using an isolated blank profile.
// Synthetic cookie only; never opens or reads the user's browser profile.
import {chromium} from '@playwright/test';
import {DatabaseSync} from 'node:sqlite';
import fs from 'node:fs';import path from 'node:path';
const root=path.resolve(import.meta.dirname,'../../..');
const dir=path.join(root,'docs/qa/edge-synthetic');fs.mkdirSync(dir,{recursive:true});
const extension=path.join(root,'docs/qa/installed/resources/edge-extension');
const context=await chromium.launchPersistentContext(path.join(dir,'profile'),{
 executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true,
 env:{...process.env,LOCALAPPDATA:path.join(dir,'local')},
 args:[`--disable-extensions-except=${extension}`,`--load-extension=${extension}`,'--no-first-run'],
});
try{
 const worker=context.serviceWorkers()[0]||await context.waitForEvent('serviceworker',{timeout:20000});
 if(!worker.url().startsWith('chrome-extension://pjeppmclfakmapnkbnkkokeiajninboe/'))throw Error('Extension identity mismatch');
 const database=path.join(dir,'local/app.flowvideo.desktop/auth/sessions.sqlite3');
 const check=async expected=>{for(let n=0;n<60;n++){if(fs.existsSync(database)){const db=new DatabaseSync(database,{readOnly:true});const row=db.prepare('select secret IS NOT NULL as present, state from sites where site=?').get('douyin');db.close();if(row?.present===expected)return row;}await new Promise(r=>setTimeout(r,500));}throw Error('Native host snapshot not received')};
 await check(0);
 await worker.evaluate(async()=>{await chrome.cookies.set({url:'https://www.douyin.com/',domain:'.douyin.com',name:'FLOW_SYNTHETIC_ACCEPTANCE',value:'not-a-real-session',path:'/',secure:true,expirationDate:Date.now()/1000+300});});
 const state=await check(1);if(state.state==='verified')throw Error('Synthetic session falsely reported logged in');
 await worker.evaluate(async()=>{await chrome.cookies.remove({url:'https://www.douyin.com/',name:'FLOW_SYNTHETIC_ACCEPTANCE'});});
 await check(0);
 console.log('PASS real Edge MV3 worker, fixed extension ID, installed registry host, cookie-change sync and deletion; isolated profile, synthetic cookie only');
}finally{await context.close();}
